//! What the OS needs from outside, and how it starts with it.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use os_core::language::spoken;
use os_core::{
    AgentProgram, AgentSettings, App, Brain, Browser, Calculator, ChatConnect, Circle, Display, Door,
    EventStore, Fetcher, FileFormat, FitCheck, Gauge, JoinDesktop, Mail, Online, OnlineSettings,
    OsError, PackageReader, PaperReader, People, PictureReader, Printer, Provider, Secrets,
    Services, Settings, Speller, ThemeShelf,
};

use super::Runtime;
use super::bus::KEPT_EVENTS;
use super::devices::Devices;
use super::matters::Matters;
use super::schedule::Schedule;
use crate::branches::Branches;
use crate::builds::Projects;
use crate::callers::Callers;
use crate::desktop::{BAR_ID, Windows};
use crate::documents::Documents;
use crate::drawer::updates::Updates;
use crate::drawer::{Checks, Memory, Shelf};
use crate::effects::{Chats, Hands, Workspace, confine};
use crate::harness::Harness;
use crate::history::History;
use crate::jobs::Jobs;
use crate::lua::load;
use crate::marking::Marking;
use crate::origin::Marks;
use crate::people::Post;
use crate::registry::Registry;
use crate::reviews::Reviews;
use crate::search::Search;
use crate::services::Links;
use crate::skills::{SkillShelf, Unpack};
use crate::spelling::Spelling;
use crate::wasm::Programs;

/// Makes an app from its id and its Lua code.
pub type AppFromSource = fn(&str, &str) -> Result<Box<dyn App>, OsError>;

/// Everything the runtime needs from outside.
pub struct RuntimeConfig {
    pub store: Box<dyn EventStore>,
    /// The folder that apps and agents can read and write.
    pub workspace: PathBuf,
    pub registry: Registry,
    /// Starts apps that agents wrote, normally `LuaApp::load`.
    pub from_source: AppFromSource,
    /// The folder with the apps in the drawer. It must be outside of the workspace.
    pub drawer: PathBuf,
    /// The folder with the apps that agents are making. It must be outside of the workspace too.
    pub builds: PathBuf,
    /// The folder with the person's skills, see [`crate::skills`]. It must be outside of the workspace too.
    pub skills: PathBuf,
    /// Folders where other programs keep skills, such as `~/.agents/skills`. The person can add those.
    pub skill_places: Vec<PathBuf>,
    /// Reads a skill that somebody sent as an archive.
    pub unpack: Option<Unpack>,
    /// `(id, name)` of every theme.
    pub themes: Vec<(String, String)>,
    /// Keeps the themes that the person adds.
    pub theme_shelf: Option<ThemeShelf>,
    /// Milliseconds since 1970.
    pub clock: Box<dyn Fn() -> u64>,
    /// The AI. Without one, the agent box only says that it is missing.
    pub brain: Option<Box<dyn Brain>>,
    /// Lets the person choose the AI in the settings. It takes the place of `brain`.
    pub agents: Option<Agents>,
    /// Agents of others that can do a request instead, see [`AgentProgram`].
    pub other_agents: Vec<AgentProgram>,
    /// Lets agents outside of SalmOS use windows, when the person wants it.
    pub door: Option<Door>,
    /// Reads web pages for the Browser app.
    pub browser: Option<Browser>,
    /// Reads an app that somebody shares as a link.
    pub package_reader: Option<PackageReader>,
    /// Gets the data of websites for apps that list them.
    pub fetcher: Option<Fetcher>,
    /// Opens photos and PDFs.
    pub pictures: Option<PictureReader>,
    /// Reads PDFs and photos for apps and agents.
    pub papers: Option<PaperReader>,
    /// Works out the formulas of tables.
    pub calculator: Option<Calculator>,
    /// Makes PDFs from documents.
    pub printer: Option<Printer>,
    /// The files that open as documents although they are no text.
    pub formats: Vec<FileFormat>,
    /// Knows how words are spelled.
    pub speller: Option<Speller>,
    /// Keeps the keys that the person enters.
    pub secrets: Option<Secrets>,
    /// Reaches the outside services that the person connects.
    pub services: Option<Services>,
    /// Keeps the person's mail.
    pub mail: Option<Mail>,
    /// Connects to chat networks.
    pub chat: Option<ChatConnect>,
    /// Reaches the server where people find each other and apps.
    pub online: Option<GoOnline>,
    /// Finds what doesn't fit into the window of an app.
    pub fits: Option<FitCheck>,
    /// Measures how busy the computer is.
    pub gauge: Option<Gauge>,
    /// The name of the person on this computer. They can choose another one in the settings.
    pub person: String,
    /// Goes to the desktop of somebody who shares a window. Without it, nothing can be shared here either.
    pub join: Option<JoinDesktop>,
}

impl RuntimeConfig {
    /// An OS with nothing around it but its files in `folder` and the clock of the computer: no agent, no
    /// network, no keys. Whoever starts one says only what is different, so that a new field here changes
    /// nothing for them.
    pub fn bare(folder: &Path, store: Box<dyn EventStore>, registry: Registry) -> RuntimeConfig {
        RuntimeConfig {
            store,
            workspace: folder.join("workspace"),
            registry,
            from_source: |id, source| Ok(Box::new(load(id, source)?)),
            drawer: folder.join("drawer"),
            builds: folder.join("builds"),
            skills: folder.join("skills"),
            skill_places: Vec::new(),
            unpack: None,
            themes: Vec::new(),
            theme_shelf: None,
            clock: Box::new(now_ms),
            brain: None,
            agents: None,
            other_agents: Vec::new(),
            door: None,
            browser: None,
            package_reader: None,
            fetcher: None,
            pictures: None,
            papers: None,
            calculator: None,
            printer: None,
            formats: Vec::new(),
            speller: None,
            secrets: None,
            services: None,
            mail: None,
            chat: None,
            online: None,
            fits: None,
            gauge: None,
            person: String::new(),
            join: None,
        }
    }
}

/// Milliseconds since 1970.
pub fn now_ms() -> u64 {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    time.map_or(0, |time| time.as_millis() as u64)
}

/// The agents that a person can choose.
pub struct Agents {
    pub providers: Vec<Provider>,
    pub connect: Connect,
}

/// Makes the agent that the settings describe. `None` when they don't name one, or when a key or
/// an address is missing. Must not wait for anything.
pub type Connect = Box<dyn Fn(&AgentSettings) -> Option<Box<dyn Brain>>>;

/// Makes the way to the server that the settings name. `None` when they name none. Must not wait for
/// anything.
pub type GoOnline = Box<dyn Fn(&OnlineSettings) -> Option<Online>>;

impl Runtime {
    /// Starts the OS and brings back the last session: windows, theme and history.
    ///
    /// It speaks the language of this thread, see [`os_core::language::speak`], unless the person chose
    /// another one in the settings.
    pub fn new(config: RuntimeConfig) -> Result<Runtime, OsError> {
        let history = History::load(config.store.as_ref(), None)?;
        let workspace = Workspace::open(&config.workspace)?;
        let mut runtime = Runtime {
            branches: Branches::open(&workspace),
            workspace,
            bar: config.registry.open(BAR_ID).ok(),
            store: config.store,
            registry: config.registry,
            from_source: Programs::open(&config.drawer).or(config.from_source),
            themes: config.themes,
            theme_shelf: config.theme_shelf,
            clock: config.clock,
            browser: config.browser,
            package_reader: config.package_reader,
            fetcher: config.fetcher,
            updates: Updates::default(),
            checks: Checks::default(),
            reviews: Reviews::default(),
            pictures: config.pictures,
            papers: config.papers,
            calculator: config.calculator,
            printer: config.printer,
            formats: config.formats,
            spelling: Spelling::new(config.speller),
            secrets: config.secrets,
            links: Links::new(config.services),
            mail: config.mail,
            chats: Chats::new(config.chat),
            go_online: config.online,
            online: None,
            circle: Circle::default(),
            post: Post::default(),
            gauge: config.gauge,
            readings: VecDeque::new(),
            next_reading_ms: 0,
            shown_second: 0,
            agents: config.agents,
            other_programs: config.other_agents,
            other_agents: Vec::new(),
            callers: Callers::new(config.door),
            theme: String::new(),
            settings: Settings::default(),
            display: Display::default(),
            computer_language: spoken(),
            copied: None,
            copied_files: Default::default(),
            copying: 0,
            to_copy: None,
            files_to_copy: None,
            for_agent: None,
            schedule: Schedule::default(),
            matters: Matters::default(),
            spaces: Vec::new(),
            in_space: None,
            invites: Vec::new(),
            devices: Devices::default(),
            guests: People::new(),
            person: config.person,
            join: config.join,
            visits: Vec::new(),
            wanted_links: Vec::new(),
            marks: Marks::default(),
            opened_private: BTreeSet::new(),
            documents: Documents::default(),
            windows: Windows::default(),
            notices: Vec::new(),
            history,
            events: VecDeque::new(),
            timer_words: BTreeMap::new(),
            queue: VecDeque::new(),
            depth: 0,
            jobs: Jobs::default(),
            questions: VecDeque::new(),
            refused: BTreeSet::new(),
            grants: Vec::new(),
            harness: Harness::new(config.brain),
            search: Search::default(),
            kept_changes: BTreeMap::new(),
            shown: Default::default(),
            marking: Marking::default(),
            memory: Memory::open(&config.drawer),
            drawer: Shelf::open(config.drawer, config.from_source),
            builds: Projects::open(config.builds),
            skill_shelf: SkillShelf::open(config.skills),
            skill_places: config.skill_places,
            unpack: config.unpack,
            fits: config.fits,
            running: Vec::new(),
            confines: confine::is_possible(),
            programs: Vec::new(),
            computing: Vec::new(),
            hands: Hands::default(),
            results: VecDeque::new(),
            version: 1,
            observed_version: 0,
            last_id: 0,
        };
        runtime.store.keep_events(KEPT_EVENTS)?;
        runtime.load_settings()?;
        runtime.load_own_words()?;
        runtime.load_devices()?;
        runtime.load_schedule()?;
        runtime.load_matters()?;
        runtime.load_marks()?;
        runtime.load_kept_changes()?;
        runtime.load_updates()?;
        runtime.load_checks()?;
        runtime.load_reviews()?;
        runtime.load_opened()?;
        runtime.load_opened_documents()?;
        runtime.load_pause()?;
        runtime.connect_agent();
        runtime.look_at_other_agents();
        runtime.go_online();
        runtime.look_at_date()?;
        runtime.restore_session()?;
        runtime.load_runs()?;
        runtime.load_branches();
        runtime.load_people()?;
        runtime.announce_changed_files();
        runtime.start_mail();
        runtime.follow_door();
        runtime.announce_opened();
        // Whatever an app does wrong here, the person must get their desktop back.
        runtime.settle_and_show_errors();
        Ok(runtime)
    }
}
