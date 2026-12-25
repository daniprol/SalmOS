//! Reads stdin on its own thread. A model can answer a question there while a command is still
//! waiting for that answer.

use std::io::BufRead;
use std::sync::mpsc::Sender;

use os_adapters::brain_stdio::{is_answer, is_unfinished};

/// What the main thread waits for.
pub enum Input {
    Command(String),
    /// A background job is done, or something arrived from the network.
    Wake,
    /// Nobody will type anything more.
    End,
}

/// Sends each answer to the brain that asked, and every other line to the main thread. When stdin
/// closes, the brain's channel closes too, so no question waits forever.
pub fn read_stdin(commands: Sender<Input>, brain: Option<Sender<String>>) {
    std::thread::spawn(move || {
        let mut answer = String::new();
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let sent = match &brain {
                Some(brain) if !answer.is_empty() || is_answer(&line) => {
                    answer.push_str(&line);
                    answer.push('\n');
                    if is_unfinished(&answer) {
                        continue;
                    }
                    brain.send(std::mem::take(&mut answer)).is_ok()
                }
                _ => commands.send(Input::Command(line)).is_ok(),
            };
            if !sent {
                return;
            }
        }
        // It fails when the program is ending already.
        let _ = commands.send(Input::End);
    });
}

pub fn waker(commands: &Sender<Input>) -> Box<dyn Fn() + Send + Sync> {
    let commands = commands.clone();
    Box::new(move || {
        let _ = commands.send(Input::Wake);
    })
}
