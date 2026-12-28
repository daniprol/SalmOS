//! A locked-down Lua state. Code in it can only compute and look at the clock: it can't reach
//! files or the network, it can't run for long, and it can't use much memory.

use std::rc::Rc;

use mlua::chunk::ChunkMode;
use mlua::debug::{Debug, DebugEvent};
use mlua::{
    Error, FromLuaMulti, Function, HookTriggers, IntoLuaMulti, Lua, LuaOptions, MultiValue, StdLib,
    Value, VmState,
};
use os_core::OsError;

use super::library;
use super::meter::Meter;

pub const MAX_MEMORY: usize = 64 * 1024 * 1024;
/// How many instructions pass between two looks at the limits.
const CHECK_EVERY: u32 = 100;

pub struct Sandbox {
    lua: Lua,
    meter: Rc<Meter>,
}

impl Sandbox {
    pub fn new() -> Result<Sandbox, OsError> {
        // `sandbox.lua` removes everything from `os` but the clock, before any other code runs.
        let libraries = StdLib::STRING | StdLib::TABLE | StdLib::MATH | StdLib::UTF8 | StdLib::OS;
        let lua = Lua::new_with(libraries, LuaOptions::new()).map_err(readable)?;
        let meter = Rc::new(Meter::default());
        let sandbox = Sandbox { lua, meter };
        sandbox.lock_down().map_err(readable)?;
        Ok(sandbox)
    }

    fn lock_down(&self) -> mlua::Result<()> {
        self.lua.set_memory_limit(MAX_MEMORY)?;
        library::install(&self.lua, &self.meter)?;

        let meter = self.meter.clone();
        let after_pcall = self.lua.create_function(move |lua, results: MultiValue| {
            meter.check()?;
            results
                .into_iter()
                .map(|result| error_as_text(lua, result))
                .collect::<mlua::Result<MultiValue>>()
        })?;
        // Only errors of `table.sort` in this file ever show its name.
        let setup = self.lua.load(include_str!("sandbox.lua")).set_name("=table.sort");
        let meter = self.meter.clone();
        let ask_time = self.lua.create_function(move |_, ()| {
            meter.ask_time();
            Ok(())
        })?;
        setup.call::<()>((after_pcall, ask_time))?;

        // The time is also checked at every call, because library functions that work on huge
        // texts are the slowest thing that one instruction can do.
        let meter = self.meter.clone();
        let triggers = HookTriggers::new().every_nth_instruction(CHECK_EVERY).on_calls();
        self.lua.set_hook(triggers, move |_, debug| {
            let is_count = debug.event() == DebugEvent::Count;
            let spent = meter.spend(if is_count { CHECK_EVERY as usize } else { 1 });
            match spent.and_then(|()| meter.check()) {
                Ok(()) => Ok(VmState::Continue),
                Err(too_long) => Err(at_line(debug, too_long.into())),
            }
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
        self.call(&self.compile(name, source)?, arguments)
    }

    /// Reads source code without running it.
    pub fn compile(&self, name: &str, source: &str) -> Result<Function, OsError> {
        let chunk = self.lua.load(source).set_name(format!("={name}")).set_mode(ChunkMode::Text);
        chunk.into_function().map_err(readable)
    }

    /// For Rust functions that a call reaches and that have limits of their own.
    pub fn meter(&self) -> Rc<Meter> {
        self.meter.clone()
    }

    pub fn call<R: FromLuaMulti>(
        &self,
        function: &Function,
        arguments: impl IntoLuaMulti,
    ) -> Result<R, OsError> {
        self.meter.start_call();
        let results = function.call(arguments);
        self.meter.end_call();
        results.map_err(readable)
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

/// Adds the place in the code that runs now, as Lua does with its own errors.
fn at_line(debug: &Debug, error: Error) -> Error {
    match (debug.source().short_src, debug.current_line()) {
        (Some(file), Some(line)) => Error::runtime(format!("{file}:{line}: {}", message_of(error))),
        _ => error,
    }
}

/// Errors from functions written in Rust are objects. Lua code expects text.
fn error_as_text(lua: &Lua, value: Value) -> mlua::Result<Value> {
    match value {
        Value::Error(error) => lua.create_string(message_of(*error)).map(Value::String),
        other => Ok(other),
    }
}

pub fn readable(error: Error) -> OsError {
    OsError::Lua(message_of(error))
}

/// Reduces a Lua error to the one line that says what is wrong and where.
fn message_of(error: Error) -> String {
    let message = match error {
        Error::CallbackError { cause, .. } => return message_of((*cause).clone()),
        Error::RuntimeError(message) | Error::SyntaxError { message, .. } => message,
        Error::MemoryError(_) => {
            format!("used too much memory (the limit is {} MB)", MAX_MEMORY / 1024 / 1024)
        }
        other => other.to_string(),
    };
    message.split("\nstack traceback:").next().unwrap_or_default().trim().to_string()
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
            "os.execute",
            "os.remove",
            "os.getenv",
            "os.exit",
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
    fn a_number_can_be_read_right_after_gsub() {
        assert_eq!(run("return tonumber(('4,50'):gsub(',', '.')) + 1").unwrap(), "5.5");
        assert_eq!(
            run("return tonumber(('9'):gsub(',', '.')) + tonumber('ff', 16)").unwrap(),
            "264"
        );
        assert_eq!(run("return tostring(tonumber(('x'):gsub('x', 'y')))").unwrap(), "nil");
        assert!(run("return tonumber()").is_err());
    }

    #[test]
    fn of_the_system_only_the_clock_is_there() {
        let names = "local names = {} for name in pairs(os) do names[#names + 1] = name end
            table.sort(names) return table.concat(names, ' ')";
        assert_eq!(run(names).unwrap(), "date time");
        assert_eq!(run("return os.date('!%Y-%m-%d %H:%M', 86400)").unwrap(), "1970-01-02 00:00");
        let noon = "return os.date('%d.%m.', os.time({ year = 2026, month = 12, day = 25 }))";
        assert_eq!(run(noon).unwrap(), "25.12.");
        assert!(run("return os.date('*t').year").unwrap().parse::<i64>().unwrap() > 2000);
        let error = run("return os.date(('%c'):rep(1e6))").unwrap_err();
        assert!(error.contains("too long"), "{error}");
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
        let caught = "local _, problem = pcall(function() return ('x'):find('[') end)
            return problem .. type(problem)";
        assert_eq!(run(caught).unwrap(), "test:1: malformed pattern (missing ']')string");
        assert!(run("x = = 1").unwrap_err().starts_with("Lua error: test:1: "));
    }
}
