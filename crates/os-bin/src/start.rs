//! Brings the OS up: themes, apps, memory, and a welcome at the very first start.

use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use os_adapters::net::{DeviceKeys, NetworkTransport};
use os_adapters::secrets::Keys;
use os_adapters::store_sqlite::SqliteEventStore;
use os_adapters::ui::print::{self, Paper};
use os_adapters::ui::{Themes, fit_check, theme_shelf, work_area};
use os_adapters::watch::watch;
use os_adapters::{browser, gauge, mail, office, online, package, paper, picture, spelling, table};
use os_core::{Actor, Display, Heard, Mail, Message, OsError, Rect, Sizes, Transport, tr, tr_with};
use os_engine::desktop::DESKTOP_ID;
use os_engine::effects::Workspace;
use os_engine::registry::Registry;
use os_engine::runtime::{GoOnline, Runtime, RuntimeConfig, now_ms};
use os_engine::{apps, lua};
use serde_json::json;

use crate::brains::{AgentParts, keys_file};
use crate::devices::Devices;
use crate::folders::Folders;
use crate::mcp;
use crate::options::Options;

/// The size of a new desktop in logical pixels.
pub const DESKTOP_SIZE: (u32, u32) = (1280, 720);

/// The built-in themes and the person's own. A broken file is reported and left out.
pub fn load_themes(options: &Options) -> Result<Themes, OsError> {
    let themes = Themes::built_in();
    themes.add_folder(&options.themes).iter().for_each(|problem| eprintln!("theme {problem}"));
    if let Some(wanted) = &options.theme
        && !themes.all().iter().any(|theme| theme.id == *wanted)
    {
        let ids: Vec<_> = themes.all().iter().map(|theme| theme.id.clone()).collect();
        let ids = ids.join(", ");
        return Err(OsError::Invalid(format!("there is no theme `{wanted}`. Choose one of {ids}")));
    }
    Ok(themes)
}

/// Keeps a second SalmOS away from the same data: both would run the timers, and each would
/// overwrite the session of the other. The lock lasts until the returned file is dropped or the
/// program ends, even when it crashes.
pub fn lock_data(options: &Options) -> Result<File, OsError> {
    let path = options.data.with_extension("lock");
    let store_error =
        |error: std::io::Error| OsError::Store(format!("{}: {error}", path.display()));
    fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).map_err(store_error)?;
    let file = File::create(&path).map_err(store_error)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::Error(error)) => Err(store_error(error)),
        Err(TryLockError::WouldBlock) => Err(OsError::Store(format!(
            "another SalmOS is using {}. Close it, or choose another file with --data",
            options.data.display()
        ))),
    }
}

/// Starts the OS where the last session ended. Call [`lock_data`] first.
pub fn start_runtime(
    options: &Options,
    themes: &Themes,
    agent: AgentParts,
) -> Result<Runtime, OsError> {
    check_workspace(options)?;
    let store = Box::new(SqliteEventStore::open(&options.data)?);
    let mut runtime = Runtime::new(RuntimeConfig {
        workspace: options.workspace.clone(),
        drawer: options.drawer.clone(),
        builds: options.builds.clone(),
        skills: options.skills.clone(),
        skill_places: skills_of_others(),
        unpack: Some(package::unpack),
        fits: Some(fit_check()),
        themes: themes.all().iter().map(|theme| (theme.id.clone(), theme.name.clone())).collect(),
        theme_shelf: Some(theme_shelf(themes, &options.themes)),
        brain: agent.brain,
        agents: agent.agents,
        browser: Some(browser::connect(options.browser.clone())),
        package_reader: Some(Arc::new(package::read)),
        fetcher: Some(Arc::new(package::fetch)),
        pictures: std::env::current_exe().ok().map(picture::connect),
        papers: std::env::current_exe().ok().map(paper::connect),
        calculator: std::env::current_exe().ok().map(table::connect),
        printer: Some(print::connect(paper())),
        formats: std::env::current_exe().map(office::formats).unwrap_or_default(),
        speller: Some(spelling::connect(options.data.with_file_name("dictionaries"))),
        gauge: Some(gauge::connect(options.workspace.clone())),
        secrets: agent.secrets,
        services: agent.services,
        other_agents: agent.programs,
        online: agent
            .keys
            .clone()
            .map(|keys| Box::new(online::connect(keys, Arc::new(now_ms))) as GoOnline),
        mail: agent.keys.and_then(|keys| open_mail(options, keys)),
        chat: agent.chat,
        door: mcp::door(options),
        person: person_name(),
        join: Some(Arc::new(join)),
        ..RuntimeConfig::bare(Path::new(""), store, find_apps(options))
    })?;
    if runtime.events().next().is_none() {
        welcome(&mut runtime, options)?;
    }
    if let Some(theme) = &options.theme {
        runtime.dispatch(desktop_message("os.theme", json!({ "id": theme })))?;
    }
    if options.scale.is_some() {
        runtime.set_scale(options.scale)?;
    }
    Ok(runtime)
}

/// Where other programs keep the skills of their agents.
fn skills_of_others() -> Vec<PathBuf> {
    let home = std::env::home_dir().filter(|home| home.is_absolute());
    let places = [".agents/skills", ".claude/skills"];
    home.iter().flat_map(|home| places.map(|place| home.join(place))).collect()
}

/// The paper that people have where this computer is.
fn paper() -> Paper {
    #[cfg(feature = "gui")]
    let locale = sys_locale::get_locale().unwrap_or_default();
    // Without a window, the same call always makes the same file.
    #[cfg(not(feature = "gui"))]
    let locale = String::new();
    Paper::usual_in(&locale)
}

/// The name with which the person signed in at this computer.
fn person_name() -> String {
    let name = ["USER", "USERNAME"].into_iter().find_map(|name| std::env::var(name).ok());
    name.unwrap_or_default()
}

/// Goes to a window that somebody else shares.
fn join(link: &str, name: &str, heard: Heard) -> Result<Box<dyn Transport>, OsError> {
    let transport = NetworkTransport::connect(&link.parse()?, name)?;
    transport.on_wake(heard);
    Ok(Box::new(transport))
}

/// The mail is in a file beside the other data. Without it, everything else works.
fn open_mail(options: &Options, keys: Arc<Keys>) -> Option<Mail> {
    let database = options.data.with_extension("mail.db");
    mail::connect(&database, keys, options.browser.clone(), Arc::new(now_ms))
        .inspect_err(|error| eprintln!("mail: {error}"))
        .ok()
}

/// Sets `changed` and calls `wake` whenever another program changes a file in the workspace.
/// Without it, everything works but windows with files can be out of date.
pub fn watch_files(options: &Options, changed: Arc<AtomicBool>, wake: impl Fn() + Send + 'static) {
    let folder = options.workspace.clone();
    let tell = move || {
        changed.store(true, Ordering::Relaxed);
        wake();
    };
    thread::spawn(move || watch(&folder, tell).inspect_err(|error| eprintln!("{error}")));
}

/// Tells the desktop how much space its windows have. The taskbar is not the same in every theme,
/// so this is needed after a change of the theme or the sizes too.
pub fn fit_to_screen(runtime: &mut Runtime, themes: &Themes, display: Display) {
    runtime.set_display(display);
    runtime.set_area(area_of(themes, runtime.theme(), runtime.sizes(), display));
}

/// The place for windows in this theme.
pub fn area_of(themes: &Themes, theme: &str, sizes: Sizes, display: Display) -> Rect {
    let (width, height) = display.room();
    let area = work_area(&themes.in_sizes(theme, sizes), width, height);
    Rect { x: area.x, y: area.y, w: area.w, h: area.h }
}

/// The certificate and the secrets for the person's other computers, in a file beside the data. A new computer
/// gets the name that its network knows.
pub fn open_devices(
    options: &Options,
    runtime: &mut Runtime,
    wake: Arc<dyn Fn() + Send + Sync>,
) -> Result<Devices, OsError> {
    runtime.suggest_device_name(&gauge::computer_name())?;
    Devices::new(DeviceKeys::open(&options.data.with_extension("devices.json"))?, wake)
}

/// Agents may create files in the workspace without a question. If the apps were in it, an agent
/// could install one that has the trust of the person at the next start.
fn check_workspace(options: &Options) -> Result<(), OsError> {
    let workspace = real_path(&options.workspace);
    if Folders::new().bundled_apps.is_some_and(|apps| real_path(&apps).starts_with(&workspace)) {
        let problem =
            "the workspace contains SalmOS itself. Choose another folder with --workspace";
        return Err(OsError::Invalid(problem.into()));
    }
    let keys = keys_file(options);
    for (flag, path) in [
        ("--apps", &options.apps),
        ("--drawer", &options.drawer),
        ("--builds", &options.builds),
        ("--skills", &options.skills),
        ("--themes", &options.themes),
        ("--data", &options.data),
        ("--keys", &keys),
    ]
    .into_iter()
    .chain(options.env_file.iter().map(|file| ("--env-file", file)))
    {
        if real_path(path).starts_with(&workspace) {
            return Err(OsError::Invalid(format!(
                "the workspace {} contains {}, and agents can write everywhere in the workspace. \
                 Choose another folder with --workspace, or move the other one with {flag}",
                options.workspace.display(),
                path.display()
            )));
        }
    }
    Ok(())
}

/// The full path without links. The end of it may not exist yet.
fn real_path(path: &Path) -> PathBuf {
    let full = std::path::absolute(path).unwrap_or_else(|_| path.into());
    let real = full.ancestors().find_map(|part| {
        let rest = full.strip_prefix(part).ok()?;
        Some(part.canonicalize().ok()?.join(rest))
    });
    real.unwrap_or(full)
}

/// Lua apps come first, because they are what people came for. A broken one is reported and
/// left out. The person's own app wins over a bundled one with the same name.
fn find_apps(options: &Options) -> Registry {
    let mut registry = Registry::new();
    let bundled = Folders::new().bundled_apps;
    // Whoever has the bundled apps doesn't need a folder with more of them.
    let own = Some(options.apps.clone()).filter(|own| bundled.is_none() || own.exists());
    for folder in bundled.iter().chain(&own) {
        let (lua_apps, problems) = lua::find_apps(folder);
        problems.iter().for_each(|problem| eprintln!("app {problem}"));
        for (info, make) in lua_apps {
            registry.add(info, make, false);
        }
    }
    apps::add_built_in(&mut registry);
    registry
}

/// The first thing that a new person sees: a note that says where they are.
fn welcome(runtime: &mut Runtime, options: &Options) -> Result<(), OsError> {
    let workspace = Workspace::open(&options.workspace)?;
    let path = format!("notes/{}.txt", tr("Welcome"));
    if !workspace.exists(&path) {
        let is_installed = Folders::new().bundled_apps.is_some();
        let program = if is_installed { "salmos" } else { "cargo run --release --" };
        workspace.write(&path, &welcome_note(program))?;
    }
    let show = json!({ "msg_type": "open_file", "payload": { "path": path } });
    let open = json!({ "app": "notes", "message": show });
    match runtime.dispatch(desktop_message("os.open", open)) {
        // The folder with the Lua apps can be anywhere. Without it there are still the others.
        Err(OsError::UnknownApp(_)) => {
            runtime.dispatch(desktop_message("os.open", json!({ "app": "files" })))
        }
        Err(error) => Err(error),
        Ok(()) => {
            let window =
                |msg_type, payload| Message::new(Actor::System, "notes", msg_type, payload);
            runtime.dispatch(window("os.resize", json!({ "w": 640, "h": 440 })))?;
            runtime.dispatch(window("os.move", json!({ "x": 320, "y": 96 })))
        }
    }
}

fn welcome_note(program: &str) -> String {
    tr_with(
        "Hello! This is your desktop.\n\nEvery window here is live. Press Ctrl+K, write this, and watch:\n\n    \
         {request}\n\nThat needs an agent. Choose one in Settings, on the page Agent. Or try the \
         small demo, which needs no key:\n\n    {program} --brain demo\n\nCtrl+Z undoes anything, also \
         what an agent did.\n\nMiss 1995? Open Settings and choose a theme.",
        &[("request", &tr("add a word count")), ("program", &program)],
    )
}

fn desktop_message(msg_type: &str, payload: serde_json::Value) -> Message {
    Message::new(Actor::System, DESKTOP_ID, msg_type, payload)
}
