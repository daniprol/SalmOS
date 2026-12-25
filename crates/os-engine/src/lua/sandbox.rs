//! A locked-down Lua state. Code in it can only compute: it can't reach files, the network or
//! the clock, it can't run for long, and it can't use much memory.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use mlua::chunk::ChunkMode;
use mlua::{
    Error, FromLuaMulti, Function, HookTriggers, IntoLuaMulti, Lua, LuaOptions, MultiValue, StdLib,
    Value, VmState,
};
use os_core::OsError;

/// One call into Lua may run this many instructions. A normal `view` needs a few thousand.
const MAX_INSTRUCTIONS: u32 = 10_000_000;
/// The backstop for code with few but slow instructions, such as copying huge strings.
const MAX_TIME: Duration = Duration::from_secs(1);
const MAX_MEMORY: usize = 64 * 1024 * 1024;
/// How many instructions pass between two looks at the limits.
const CHECK_EVERY: u32 = 100;

const TOO_LONG: &str = "stopped because it ran too long (is there an endless loop?)";

pub struct Sandbox {
    lua: Lua,
    meter: Rc<Meter>,
}

/// What the current call has used so far.
struct Meter {
    instructions: Cell<u32>,
    started: Cell<Instant>,
}

impl Meter {
    fn reset(&self) {
        self.instructions.set(0);
        self.started.set(Instant::now());
    }

    fn check(&self) -> mlua::Result<()> {
        if self.instructions.get() > MAX_INSTRUCTIONS || self.started.get().elapsed() > MAX_TIME {
            return Err(Error::runtime(TOO_LONG));
        }
        Ok(())
    }
}

impl Sandbox {
    pub fn new() -> Result<Sandbox, OsError> {
        let libraries = StdLib::STRING | StdLib::TABLE | StdLib::MATH | StdLib::UTF8;
        let lua = Lua::new_with(libraries, LuaOptions::new()).map_err(readable)?;
        let meter = Rc::new(Meter { instructions: Cell::new(0), started: Instant::now().into() });
        let sandbox = Sandbox { lua, meter };
        sandbox.lock_down().map_err(readable)?;
        Ok(sandbox)
    }

    fn lock_down(&self) -> mlua::Result<()> {
        self.lua.set_memory_limit(MAX_MEMORY)?;

        let meter = self.meter.clone();
        let still_running = self.lua.create_function(move |_, values: MultiValue| {
            meter.check()?;
            Ok(values)
        })?;
        self.lua.load(include_str!("sandbox.lua")).call::<()>(still_running)?;

        let meter = self.meter.clone();
        let every = HookTriggers::new().every_nth_instruction(CHECK_EVERY);
        self.lua.set_hook(every, move |_, _| {
            meter.instructions.set(meter.instructions.get().saturating_add(CHECK_EVERY));
            meter.check()?;
            Ok(VmState::Continue)
        })
    }

    /// Runs source code. `name` appears in error messages, as in `notes.lua:12: ...`, and the
    /// code can read `arguments` with `...`.
    pub fn run<R: FromLuaMulti>(
        &self,
        name: &str,
        source: &str,
        arguments: impl IntoLuaMulti,
    ) -> Result<R, OsError> {
        self.meter.reset();
        let chunk = self.lua.load(source).set_name(format!("={name}")).set_mode(ChunkMode::Text);
        chunk.call(arguments).map_err(readable)
    }

    pub fn call<R: FromLuaMulti>(
        &self,
        function: &Function,
        arguments: impl IntoLuaMulti,
    ) -> Result<R, OsError> {
        self.meter.reset();
        function.call(arguments).map_err(readable)
    }

    /// The function that the app defined under this name, if any.
    pub fn function(&self, name: &str) -> Option<Function> {
        self.lua.globals().raw_get(name).ok()
    }

    pub fn global(&self, name: &str) -> Result<Value, OsError> {
        self.lua.globals().raw_get(name).map_err(readable)
    }

    pub fn lua(&self) -> &Lua {
        &self.lua
    }
}

/// Reduces a Lua error to the one line that says what is wrong and where.
pub fn readable(error: Error) -> OsError {
    let message = match error {
        Error::CallbackError { cause, .. } => return readable((*cause).clone()),
        Error::RuntimeError(message) | Error::SyntaxError { message, .. } => message,
        Error::MemoryError(_) => {
            format!("used too much memory (the limit is {} MB)", MAX_MEMORY / 1024 / 1024)
        }
        other => other.to_string(),
    };
    let first_part = message.split("\nstack traceback:").next().unwrap_or_default();
    OsError::Lua(first_part.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(source: &str) -> Result<String, String> {
        Sandbox::new().unwrap().run("test", source, ()).map_err(|error| error.to_string())
    }

    #[test]
    fn nothing_leads_out_of_the_sandbox() {
        for name in [
            "os",
            "io",
            "package",
            "require",
            "load",
            "loadfile",
            "dofile",
            "loadstring",
            "debug",
            "collectgarbage",
            "coroutine",
            "print",
            "warn",
            "setmetatable",
            "getmetatable",
            "string.dump",
            "xpcall",
        ] {
            assert_eq!(run(&format!("return tostring({name})")).unwrap(), "nil", "{name}");
        }
        assert!(run("return ('').dump(function() end)").is_err());
        assert!(run("\u{1b}Lua").is_err(), "compiled code must be refused");
    }

    #[test]
    fn the_everyday_library_works() {
        let source = "local t = {3, 1, 2}; table.sort(t)
            return table.concat(t, ',') .. ('ab'):rep(2, '-') .. math.floor(2.5) .. utf8.len('é')";
        assert_eq!(run(source).unwrap(), "1,2,3ab-ab21");
    }

    #[test]
    fn endless_loops_are_stopped() {
        for source in [
            "while true do end",
            "while true do pcall(function() while true do end end) end",
            "local function again() pcall(again) return again() end again()",
            "while true do pcall(error) end",
            "table.sort({1, 2, 3}, function() while true do end end)",
            "return ('x'):gsub('x', function() while true do end end)",
            "local big = ('x'):rep(3e7) while true do local copy = big .. 'y' end",
        ] {
            let error = run(source).unwrap_err();
            assert!(error.contains("ran too long"), "{source}: {error}");
        }
        assert_eq!(run("return (''):rep(1e18)").unwrap(), "");
    }

    #[test]
    fn an_endless_loop_does_not_break_the_next_call() {
        let sandbox = Sandbox::new().unwrap();
        assert!(sandbox.run::<()>("test", "while true do end", ()).is_err());
        assert_eq!(sandbox.run::<i64>("test", "return 1 + 1", ()).unwrap(), 2);
    }

    #[test]
    fn memory_bombs_are_stopped() {
        for source in [
            "return ('x'):rep(1e9)",
            "local s = 'x' while true do s = s .. s end",
            "local t = {} while true do t[#t + 1] = {{}, {}, {}, {}} end",
        ] {
            let error = run(source).unwrap_err();
            assert!(error.contains("too much memory"), "{source}: {error}");
        }
    }

    #[test]
    fn errors_are_one_line_with_a_position() {
        assert_eq!(run("\nerror('no')").unwrap_err(), "Lua error: test:2: no");
        assert!(run("x = = 1").unwrap_err().starts_with("Lua error: test:1: "));
    }
}
