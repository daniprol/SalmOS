//! A WebAssembly program, and one run of it. Each run begins with fresh memory, so that a program that
//! went wrong can't spoil the next one, and nothing is hidden from Undo.

use std::fmt;
use std::sync::OnceLock;

use os_core::OsError;
use wasmi::{
    Config, Engine, Error, Linker, Module, Store, StoreLimits, StoreLimitsBuilder, TrapCode,
};

use super::wasi::{self, Pipes};

/// The most steps of one call. The desktop waits for it, on a normal computer less than half a second.
const MAX_STEPS: u64 = 1_000_000_000;
/// The most memory of one call.
const MAX_MEMORY: usize = 64 * 1024 * 1024;
/// The largest program.
const MAX_SIZE: usize = 8 * 1024 * 1024;
/// How many functions can wait for each other.
const MAX_DEPTH: usize = 10_000;

pub struct Program {
    module: Module,
    linker: Linker<Run>,
}

/// What belongs to one run.
pub(super) struct Run {
    pub pipes: Pipes,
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
        let limits = StoreLimitsBuilder::new().memory_size(MAX_MEMORY).table_elements(100_000);
        let limits = limits.instances(1).memories(1).trap_on_grow_failure(true).build();
        let mut store = Store::new(engine(), Run { pipes: Pipes::new(input), limits });
        store.limiter(|run| &mut run.limits);
        store.set_fuel(MAX_STEPS).map_err(problem)?;
        let result = self
            .linker
            .instantiate_and_start(&mut store, &self.module)
            .and_then(|instance| instance.get_typed_func::<(), ()>(&store, "_start"))
            .and_then(|start| start.call(&mut store, ()));
        let pipes = store.into_data().pipes;
        match result {
            Ok(()) => Ok(pipes.output),
            Err(error) if error.i32_exit_status() == Some(0) => Ok(pipes.output),
            Err(error) => Err(explain(&error, &pipes)),
        }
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
fn explain(error: &Error, pipes: &Pipes) -> OsError {
    match error.as_trap_code() {
        Some(TrapCode::OutOfFuel) => return problem("it took too long, so SalmOS stopped it"),
        Some(TrapCode::GrowthOperationLimited) => return problem("it needs more than 64 MB"),
        _ => {}
    }
    let said = String::from_utf8_lossy(&pipes.errors);
    if said.trim().is_empty() { problem(error) } else { problem(said.trim()) }
}

/// A mistake in the program, for whoever writes it.
pub(super) fn problem(text: impl fmt::Display) -> OsError {
    OsError::Invalid(format!("the program of this app: {text}"))
}
