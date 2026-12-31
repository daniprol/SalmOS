//! `--headless`: the whole OS without a screen, driven by commands from stdin or `--run`. For
//! tests, scripts, servers, and models that play the person, the agent, or both.
//!
//! - [`input`]: reads stdin on its own thread and decides what each line is.
//! - [`commands`]: what the commands do.
//! - [`hands`]: the commands that use the keyboard and the mouse.
//! - [`giving`]: files from outside of the workspace.
//! - [`film`]: pictures of a whole session.
//!
//! Every command waits until the work that it caused is done, so a script always gives the same
//! result. A question for a person is no work: the command ends, and the next one can answer. The same
//! goes for a program in a terminal that waits for the keyboard, and for a page where the person signs in.
//! After `start`, the commands don't wait for the agent either, so the person can work beside it.

mod commands;
mod film;
mod giving;
mod hands;
mod input;
mod widgets;

use std::io::{IsTerminal, Write};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use os_adapters::net::Wake;
use os_adapters::ui::HeadlessRenderer;
use os_core::display::suited_scale;
use os_core::{Actor, Desktop, Display, Message, OsError};
use os_engine::effects::Workspace;
use os_engine::runtime::Runtime;

use crate::brains::AgentParts;
use crate::devices::Devices;
use crate::options::{BrainChoice, Options};
use crate::sharing::{NEARBY, Sharing};
use crate::{brains, start};
use film::Film;
use input::Input;

/// How long remote people wait at most for news while a command is running.
const NEWS: Duration = Duration::from_millis(50);
/// A program in a terminal that shows nothing new for this long waits for the person.
const QUIET: Duration = Duration::from_secs(1);
/// How long to look at one that always shows something new, such as `top`, and how long to wait for the
/// first words of one that is starting. PowerShell can need more than a second.
const PATIENCE: Duration = Duration::from_secs(5);
/// How many pixels a picture has for each pixel of a screen that nobody gave a size.
const SHARP: f32 = 2.0;

pub fn run(options: &Options) -> Result<ExitCode, OsError> {
    let has_stdio_brain = options.brain() == BrainChoice::Stdio;
    let is_script = !options.run.is_empty();
    let is_person = !is_script && !has_stdio_brain && std::io::stdin().is_terminal();

    let (sender, inputs) = channel();
    let (answers, brain_answers) = channel();
    let agent = brains::connect(options, brain_answers)?;
    let _lock = start::lock_data(options)?;
    let mut headless = Headless::start(options, agent, input::waker(&sender))?;
    headless.runtime.on_wake(input::waker(&sender));
    let waking = sender.clone();
    if let Some(invitation) = headless.sharing.invite_all(&mut headless.runtime, &headless.devices)
    {
        headless.print(&invitation)?;
    }
    if !is_script || has_stdio_brain {
        input::read_stdin(sender, has_stdio_brain.then_some(answers));
    }

    headless.settle()?;
    // A script must always give the same result, so nothing from outside may come between.
    let files_changed = Arc::new(AtomicBool::new(false));
    if !is_script && !has_stdio_brain {
        start::watch_files(options, files_changed.clone(), input::waker(&waking));
    }
    if is_script {
        for command in &options.run {
            if !headless.obey(command)? {
                break;
            }
        }
        return Ok(headless.exit_code());
    }
    if is_person {
        println!("SalmOS without a window. `help` lists the commands.");
    }
    headless.prompt(is_person)?;
    loop {
        match inputs.recv_timeout(headless.runtime.time_to_tick()) {
            Ok(Input::Command(line)) => {
                if !headless.obey(&line)? {
                    break;
                }
                headless.prompt(is_person)?;
            }
            // A shared desktop without a terminal goes on until somebody stops the program.
            Ok(Input::End) if !headless.sharing.is_server() => break,
            Ok(Input::End | Input::Wake) | Err(RecvTimeoutError::Timeout) => {
                if files_changed.swap(false, Ordering::Relaxed) {
                    headless.runtime.files_changed();
                }
                headless.runtime.tick();
                headless.share()?;
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    Ok(if is_person { ExitCode::SUCCESS } else { headless.exit_code() })
}

struct Headless {
    runtime: Runtime,
    renderer: HeadlessRenderer,
    sharing: Sharing,
    devices: Devices,
    /// Whose commands these are.
    actor: Actor,
    /// Where the commands of a guest can read and make files. The person's can do it everywhere.
    guest_files: Option<Workspace>,
    /// Whether stdout is only for JSON, because the stdio brain asks its questions there.
    json_lines: bool,
    screenshot_scale: f32,
    /// The size of the screen in pixels.
    size: (u32, u32),
    film: Option<Film>,
    /// Whether the commands go on while an agent thinks. From `start` to the next `wait`.
    beside_agent: bool,
    /// Whether a command failed.
    failed: bool,
}

impl Headless {
    fn start(options: &Options, agent: AgentParts, wake: Wake) -> Result<Self, OsError> {
        let themes = start::load_themes(options)?;
        let mut runtime = start::start_runtime(options, &themes, agent)?;
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::from(wake);
        let devices = start::open_devices(options, &mut runtime, wake.clone())?;
        let sharing = Sharing::new(options.server.as_deref(), devices.identity(), NEARBY, wake)?;
        let size = options.size.unwrap_or(start::DESKTOP_SIZE);
        let display = display(size, &runtime);
        start::fit_to_screen(&mut runtime, &themes, display);
        let json_lines = options.brain() == BrainChoice::Stdio;
        // Whoever answers as the model also types the commands, so they are not the person.
        let is_guest = json_lines && !options.allow_permit;
        let guest_files = is_guest.then(|| Workspace::open(&options.workspace)).transpose()?;
        let scale = if options.size.is_some() { 1.0 } else { SHARP };
        let film = options.film.clone().map(|folder| Film::new(folder, scale)).transpose()?;
        Ok(Headless {
            runtime,
            renderer: HeadlessRenderer::new(themes, display),
            sharing,
            devices,
            actor: if is_guest { Actor::Remote("stdio".into()) } else { Actor::Human },
            guest_files,
            json_lines,
            screenshot_scale: scale,
            size,
            film,
            beside_agent: false,
            failed: false,
        })
    }

    /// What is on this screen now, which can be the desktop of another device.
    fn desktop(&mut self) -> Desktop {
        let own = self.runtime.desktop();
        let display = display(self.size, &self.runtime);
        self.devices.shown(own, &self.runtime, &self.renderer.themes, display)
    }

    /// Does what the person wants, here or on another device.
    fn dispatch(&mut self, message: Message) -> Result<(), OsError> {
        self.devices.send(message).map_or(Ok(()), |message| self.runtime.dispatch(message))
    }

    /// Runs one line and prints the result. Returns false when the program should end.
    fn obey(&mut self, line: &str) -> Result<bool, OsError> {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            return Ok(true);
        }
        if line == "quit" {
            return Ok(false);
        }
        match self.execute(line) {
            Ok(text) => self.print(text.trim_end())?,
            Err(problem) => {
                self.failed = true;
                self.print(&format!("error: {problem}"))?;
            }
        }
        Ok(true)
    }

    fn settle(&mut self) -> Result<(), OsError> {
        self.settle_for(QUIET)
    }

    /// Works until nothing is left to do, and keeps the remote people up to date meanwhile. A program
    /// in a terminal may go on for ever, so it only has to be quiet for a while, and not even that. The
    /// same goes for a web page that moves.
    fn settle_for(&mut self, quiet: Duration) -> Result<(), OsError> {
        let started = Instant::now();
        let mut last_news = (self.runtime.version(), started);
        loop {
            let mut is_idle = self.runtime.run_until_idle(NEWS);
            if let Some(found) = self.runtime.new_found().filter(|_| !self.devices.is_away()) {
                let desktop = self.desktop();
                self.renderer.controller.show_found(found, &desktop);
            }
            if let Some(files) = self.runtime.files_for_agent() {
                let desktop = self.desktop();
                self.renderer.controller.give_files(files, &desktop);
            }
            if self.runtime.version() != last_news.0 {
                last_news = (self.runtime.version(), Instant::now());
            }
            let is_quiet =
                last_news.1.elapsed() >= quiet && !self.runtime.has_starting_terminal(PATIENCE);
            is_idle |= is_quiet && self.runtime.runs_only_terminals();
            is_idle |= started.elapsed() >= PATIENCE && self.runtime.runs_only_endless();
            is_idle |= self.runtime.waits_only_for_sign_in();
            is_idle |= self.beside_agent && self.runtime.waits_only_for_models();
            let display = display(self.size, &self.runtime);
            start::fit_to_screen(&mut self.runtime, &self.renderer.themes, display);
            self.renderer.show_on(display);
            if self.film.is_some() {
                let desktop = self.desktop();
                let film = self.film.as_mut();
                film.map_or(Ok(()), |film| film.look(&desktop, &mut self.renderer))?;
            }
            let got_messages = self.share()?;
            if is_idle && !got_messages {
                return Ok(());
            }
            self.renderer.pass(NEWS);
        }
    }

    /// Exchanges news with the remote people. Returns whether they did something.
    fn share(&mut self) -> Result<bool, OsError> {
        let mut news = self.sharing.news();
        let messages = self.sharing.received();
        let got_messages = !messages.is_empty();
        for message in messages {
            self.runtime.act(message);
        }
        let has_news = self.devices.step(&mut self.runtime, &mut self.sharing)?;
        news.extend(self.sharing.follow(&mut self.runtime, &self.devices));
        self.sharing.publish(&mut self.runtime);
        news.iter().try_for_each(|line| self.print(line))?;
        Ok(got_messages || has_news)
    }

    /// Prints one result. For a program that reads JSON lines, it is one line.
    fn print(&self, text: &str) -> Result<(), OsError> {
        let text = if self.json_lines {
            serde_json::json!({ "output": text }).to_string()
        } else {
            text.into()
        };
        writeln!(std::io::stdout(), "{text}").map_err(output_error)
    }

    fn prompt(&self, is_person: bool) -> Result<(), OsError> {
        if !is_person {
            return Ok(());
        }
        let mut stdout = std::io::stdout();
        write!(stdout, "> ").and_then(|()| stdout.flush()).map_err(output_error)
    }

    fn exit_code(&self) -> ExitCode {
        if self.failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
    }
}

/// A screen on which the person can choose another scale, as on a real one.
fn display(size: (u32, u32), runtime: &Runtime) -> Display {
    Display::new(size, size, suited_scale(size, None), runtime.scale())
}

fn output_error(error: std::io::Error) -> OsError {
    OsError::File(format!("can't write to stdout: {error}"))
}
