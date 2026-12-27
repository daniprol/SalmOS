//! A WebAssembly program, and one run of it. Each run begins with fresh memory, so that a program that
//! went wrong can't spoil the next one, and nothing is hidden from Undo.

use std::fmt;
use std::fs::File;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use os_core::OsError;
use wasmi::{
    Config, Engine, Error, Linker, Module, Store, StoreLimits, StoreLimitsBuilder, TrapCode,
    TypedResumableCall,
};

use super::files::Files;
use super::wasi::{self, Pipes};

/// How far a program goes before SalmOS looks at it. On a normal computer that is less than half a second. A step
/// is no measure for work: a program with one huge function, such as SQLite, uses up many more of them for the same.
const STEPS: u64 = 1_000_000_000;
const MEGABYTE: usize = 1024 * 1024;
/// The largest program.
const MAX_SIZE: usize = 8 * 1024 * 1024;
/// How many functions can wait for each other.
const MAX_DEPTH: usize = 10_000;

/// How much one call may use.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// How long it may go on after its first billion steps.
    pub time: Duration,
    /// In megabytes.
    pub memory: usize,
}

impl Limits {
    /// The desktop waits for it.
    pub const CALL: Limits = Limits { time: Duration::ZERO, memory: 64 };
    /// Nobody waits but the window that asked for it.
    pub const COMPUTE: Limits = Limits { time: Duration::from_secs(120), memory: 256 };
}

pub struct Program {
    module: Module,
    linker: Linker<Run>,
}

/// What belongs to one run.
pub(super) struct Run {
    pub pipes: Pipes,
    pub files: Files,
    limits: StoreLimits,
}

impl Program {
    /// Reads and checks a program. Nothing in it runs.
    pub fn new(bytes: &[u8]) -> Result<Program, OsError> {
        if bytes.len() > MAX_SIZE {
            return Err(problem("it is larger than 8 MB"));
        }
        let module = Module::new(engine(), bytes).map_err(problem)?;
        if module.get_export("_start").is_none() {
            return Err(problem("it has no `_start`. Compile it as a program for WASI"));
        }
        let linker = wasi::link(&module)?;
        Ok(Program { module, linker })
    }

    /// Starts the program with this input, and waits for its end. Returns its output.
    pub fn run(&self, input: Vec<u8>) -> Result<Vec<u8>, OsError> {
        self.run_within(Limits::CALL, input, Vec::new(), &AtomicBool::new(false))
    }

    /// The same with files that it can read, until it ends or `is_over` says that nobody needs the answer.
    pub fn run_within(
        &self,
        limits: Limits,
        input: Vec<u8>,
        files: Vec<(String, File)>,
        is_over: &AtomicBool,
    ) -> Result<Vec<u8>, OsError> {
        let memory =
            StoreLimitsBuilder::new().memory_size(limits.memory * MEGABYTE).table_elements(100_000);
        let memory = memory.instances(1).memories(1).trap_on_grow_failure(true).build();
        let run = Run { pipes: Pipes::new(input), files: Files::new(files), limits: memory };
        let mut store = Store::new(engine(), run);
        store.limiter(|run| &mut run.limits);
        let result = self.run_in_turns(&mut store, limits.time, is_over);
        let pipes = store.into_data().pipes;
        match result {
            Ok(()) => Ok(pipes.output),
            Err(error) if error.i32_exit_status() == Some(0) => Ok(pipes.output),
            Err(error) => Err(explain(&error, &pipes, limits)),
        }
    }

    fn run_in_turns(
        &self,
        store: &mut Store<Run>,
        time: Duration,
        is_over: &AtomicBool,
    ) -> Result<(), Error> {
        store.set_fuel(STEPS)?;
        let instance = self.linker.instantiate_and_start(&mut *store, &self.module)?;
        let start = instance.get_typed_func::<(), ()>(&*store, "_start")?;
        let mut call = start.call_resumable(&mut *store, ())?;
        let mut started = None;
        loop {
            let rest = match call {
                TypedResumableCall::Finished(()) => break,
                TypedResumableCall::HostTrap(trap) => {
                    let error = trap.host_error();
                    let code = error.i32_exit_status().map(Error::i32_exit);
                    return Err(code.unwrap_or_else(|| Error::new(error.to_string())));
                }
                TypedResumableCall::OutOfFuel(rest) => rest,
            };
            let has_ended = time.is_zero()
                || started.get_or_insert_with(Instant::now).elapsed() >= time
                || is_over.load(Ordering::Relaxed);
            if has_ended {
                return Err(TrapCode::OutOfFuel.into());
            }
            store.set_fuel(STEPS.max(rest.required_fuel()))?;
            call = rest.resume(&mut *store)?;
        }
        Ok(())
    }
}

/// One for all programs. It has the settings, and nothing of a program.
fn engine() -> &'static Engine {
    static ENGINE: OnceLock<Engine> = OnceLock::new();
    ENGINE.get_or_init(|| {
        let mut config = Config::default();
        config.consume_fuel(true).set_max_recursion_depth(MAX_DEPTH);
        Engine::new(&config)
    })
}

/// What the program wrote about its mistake says more than how it ended.
fn explain(error: &Error, pipes: &Pipes, limits: Limits) -> OsError {
    match error.as_trap_code() {
        Some(TrapCode::OutOfFuel) => return problem("it took too long, so SalmOS stopped it"),
        Some(TrapCode::GrowthOperationLimited) => {
            return problem(format!("it needs more than {} MB", limits.memory));
        }
        _ => {}
    }
    let said = String::from_utf8_lossy(&pipes.errors);
    if said.trim().is_empty() { problem(error) } else { problem(said.trim()) }
}

/// A mistake in the program, for whoever writes it.
pub(super) fn problem(text: impl fmt::Display) -> OsError {
    OsError::Invalid(format!("the program of this app: {text}"))
}
