//! Starts a program of others in the copy that it works on, with limits that it can't take off, and ends it with
//! everything that it started.

use std::io::{self, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use os_core::{HowToStart, Started};

use crate::effects::confine::{self, Confinement};
use crate::effects::environment;

/// How much is kept of what the program complains about, in bytes.
const MAX_WORDS: usize = 2_000;

/// A program that runs. It ends with this value.
pub(crate) struct Running {
    child: Child,
    limits: Confinement,
}

impl Running {
    /// Starts it in `folder`. There is no way to start one without limits.
    #[cfg_attr(not(target_os = "linux"), allow(unreachable_code, unused_variables))]
    pub fn start(how: &HowToStart, folder: &Path) -> io::Result<(Running, Started)> {
        let limits = Confinement::new(folder, folder, true)?.with(&how.reads);
        for (name, content) in &how.files {
            limits.put(name, content)?;
        }
        let mut program = Command::new(&how.program);
        program
            .args(&how.arguments)
            .current_dir(folder)
            .env_clear()
            .envs(environment(Some(&limits)))
            .envs(how.variables.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let child = confine::start(Some(&limits), || program.spawn())?;
        let mut running = Running { child, limits };
        let child = &mut running.child;
        let (Some(input), Some(output), Some(errors)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return Err(io::ErrorKind::BrokenPipe.into());
        };
        let started = Started {
            folder: folder.into(),
            input: Box::new(input),
            output: Box::new(output),
            last_words: listen(errors),
        };
        Ok((running, started))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // First the ones that it started, because nobody knows them anymore when it is gone. One that hides on purpose
        // can stay, but by then nothing is left for it to change, see `branches/settling.rs`.
        self.limits.end_family(self.child.id());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Reads all that comes, so that the program never waits for it, and remembers the end.
fn listen(mut errors: impl Read + Send + 'static) -> Arc<dyn Fn() -> String + Send + Sync> {
    let words = Arc::new(Mutex::new(Vec::new()));
    let heard = words.clone();
    thread::spawn(move || {
        let mut buffer = [0; 4096];
        while let Ok(length @ 1..) = errors.read(&mut buffer) {
            let mut words = heard.lock().unwrap_or_else(PoisonError::into_inner);
            words.extend_from_slice(&buffer[..length]);
            let too_many = words.len().saturating_sub(MAX_WORDS);
            words.drain(..too_many);
        }
    });
    Arc::new(move || {
        let words = words.lock().unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&words).trim().into()
    })
}
