//! The SalmOS contracts. Everything else in the workspace depends on this crate, and this
//! crate depends on nothing but serde, serde_json and thiserror. Read it top to bottom to understand the whole OS:
//!
//! 1. [`ui`]: what a window can contain (the widget tree).
//! 2. [`event`]: what can happen (messages) and what an app can ask for (commands).
//! 3. [`app`]: what an app is, and [`system`]: what system apps see of the OS.
//! 4. [`agent`]: what an AI agent sees and the tools it has, [`quick`]: a question without tools,
//!    [`changes`] and [`filling`]: what it answers with and what the person just did, and [`idea`]: what a model suggests.
//! 5. [`history`]: what is remembered, so that anything can be undone.
//! 6. [`page`]: a web page as data.
//! 7. [`picture`]: pictures, and the files that are shown as one.
//! 8. [`found`]: what a search in the agent box finds.
//! 9. [`terminal`]: colors, the cursor, and how a shell command runs.
//! 10. [`schedule`]: what the agent does at a certain time.
//! 11. [`settings`]: what a person can set, and where keys go.
//! 12. [`shortcut`]: the keyboard shortcuts.
//! 13. [`usage`]: what the language models cost.
//! 14. [`activity`]: what the computer and the agent are busy with.
//! 15. [`mode`]: how much the agent may do without a question, and [`foreign`]: what it has read that is not
//!     from the person.
//! 16. [`run`]: what the agents work on, step by step.
//! 17. [`service`]: outside services such as GitHub, and their tools, and [`server`]: those that the person adds.
//! 18. [`build`]: an app that an agent is making.
//! 19. [`branch`]: a copy of the files that an agent works on.
//! 20. [`language`]: the words in the language of the person.
//! 21. [`chat`]: chat with other people over IRC.
//! 22. [`mail`]: letters, accounts, and what can be done with them.
//! 23. [`display`]: how large everything is on the screen.
//! 24. [`share`]: who sees which part of the desktop, and as whom.
//! 25. [`package`]: apps, themes and more on their way from one computer to another.
//! 26. [`program`]: an app that is a WebAssembly program, and how SalmOS talks with it.
//! 27. [`people`]: others who use SalmOS, and what goes between their agents.
//! 28. [`circle`]: whom the person knows, and what went between them.
//! 29. [`online`]: the small server between them.
//! 30. [`typing`]: two people in the same text.
//! 31. [`remote`]: a copy of somebody else's desktop.
//! 32. [`document`]: open documents, and the steps that change them.
//! 33. [`spelling`]: the words that are spelled wrong.
//! 34. [`ports`]: the traits that connect the engine to the outside world.
//! 35. [`diff`]: what a file or a piece of code was, and what it becomes.
//! 36. [`calendar`]: days, as a person and a program write them.
//! 37. [`error`]: how an operation fails.
//! 38. [`skill`]: how to do one kind of work, written down for an agent.
//! 39. [`memory_store`]: an event store in memory, for tests and demos.
//! 40. [`version`]: the number of a SalmOS.
//! 41. [`marks`]: what an agent did in a window, and what the person should look at, and [`doubts`]:
//!     what plain code finds odd in it.
//! 42. [`taking`]: files that a person drops or pastes, and what a window does with them.
//! 43. [`handing`]: rows, tasks and letters that go from one window to another.
//! 44. [`paper`]: what an app or a model can read in PDFs, scans and photos.
//! 45. [`matter`]: work of the agent that takes days or weeks, and what it waits for.
//! 46. [`caller`]: agents outside of SalmOS that use its windows.

pub mod activity;
pub mod agent;
pub mod app;
pub mod branch;
pub mod build;
pub mod calendar;
pub mod caller;
pub mod changes;
pub mod chat;
pub mod checks;
pub mod circle;
pub mod diff;
pub mod display;
pub mod document;
pub mod doubts;
pub mod error;
pub mod event;
pub mod filling;
pub mod foreign;
pub mod found;
pub mod handing;
pub mod history;
pub mod idea;
pub mod language;
pub mod mail;
pub mod marks;
pub mod matter;
pub mod memory_store;
pub mod mode;
pub mod online;
pub mod other_agent;
pub mod package;
pub mod page;
pub mod paper;
pub mod people;
pub mod picture;
pub mod ports;
pub mod program;
pub mod quick;
pub mod remote;
pub mod review;
pub mod run;
pub mod schedule;
pub mod server;
pub mod service;
pub mod settings;
pub mod share;
pub mod shortcut;
pub mod skill;
pub mod spelling;
pub mod system;
pub mod taking;
pub mod terminal;
pub mod typing;
pub mod ui;
pub mod usage;
pub mod version;

pub use activity::{Gauge, Own, Reading, Share, Work, WorkItem, WorkKind};
pub use agent::{AgentRequest, Progress, ToolCall, ToolResult};
pub use app::{App, AppState, CARD, Capability, MessageFields, PartNames, message_fields};
pub use branch::{Attempt, Branch, BranchChange, BranchChanges, BranchFile, BranchState};
pub use build::{Build, BuildPart, BuildState, Checks, FitCheck};
pub use calendar::{Date, weekday_names};
pub use caller::{
    AnswerCaller, Caller, CallerNews, Door, HearCaller, OpenDoor, Outside, WayIn,
};
pub use changes::{Changes, Entry, JustDid, LineChange};
pub use chat::{
    ChatAction, ChatConnect, ChatLink, ChatNews, ChatOrder, ChatSignIn, HearChat, IrcLine, Network,
    SayKind,
};
pub use checks::{Check, CheckWish};
pub use circle::{Answer, Circle, GitHubSignIn, Group, Lookup, Talk, TalkKind};
pub use diff::{DiffKind, DiffLine};
pub use display::{Display, Sizes};
pub use document::{
    Align, Block, Calculator, Changed, Comment, CommentChange, DocumentLook, FileFormat, FileLines,
    Line, LineKind, Mark, MarkLook, Printer, Replace, Seen, Selection, Spot, Step, Style,
    StyleHere, TableChange, TableShape, TakeBack,
};
pub use error::OsError;
pub use event::{Actor, Command, EventRecord, Message};
pub use filling::{Cells, Fill, FilledRow};
pub use foreign::Source;
pub use found::Found;
pub use handing::{
    Fit, GivenRow, HeldRows, RowsGo, Values, as_text, how_many, is_same_name, rows_given,
    rows_in_table, rows_in_text, where_rows_go,
};
pub use history::{
    Change, ChangeKind, FileSwap, FileVersion, JournalStep, Place, Rect, SavedWindow, Side, Timer,
    ViewOf,
};
pub use idea::{Idea, Ideas, IdeasState, OfferedIdea};
pub use language::{Language, fill, to_translate, tr, tr_with, translation};
pub use mail::{Mail, MailAction, MailAnswer, MailFile, MailNews, mail_key};
pub use marks::{AgentMark, MarkKind, MarkPlace, MarkSource, Remark, WindowMarks};
pub use matter::{Happened, MATTER, Matter, MatterEvent, MatterState, Round, Tells, Wait};
pub use memory_store::InMemoryEventStore;
pub use mode::{Mode, yolo_warning};
pub use online::{
    Arrived, GitHubState, GitHubStep, Listing, MarketAction, Online, Outgoing, Search,
};
pub use other_agent::{AgentProgram, HowToStart, OtherAgent, OtherState, Started};
pub use package::{Installed, May, Package, PackageKind, PackageReader, PackageSource, PackedFile};
pub use page::{Browsed, Browser, Fetched, Fetcher, Page, PageAction, PagePart};
pub use paper::{Paper, PaperReader, PictureForModel, Want};
pub use people::{AnswerRule, Card, Contact, PeerMessage, Person};
pub use picture::{OpenedPicture, Picture, PictureInText, PictureReader};
pub use ports::{Brain, EventStore, NetPacket, PatchOp, Renderer, ThemeShelf, Transport};
pub use program::{Around, Computer, Job, ProgramAsk, ProgramCall, ProgramStart, ProgramUpdate};
pub use quick::{Form, Quick, QuickAnswer};
pub use remote::{Heard, JoinDesktop, People, RemoteDesktop, Welcome, clean_name};
pub use review::{Odd, Review, ReviewState};
pub use run::{
    Conversation, NeededService, NeededState, Outcome, PlanItem, Run, RunStep, StepKind, StepState,
    Unsure,
};
pub use schedule::{Day, LastRun, Plan, Repeat, ScheduledTask};
pub use server::{Added, Adding, FoundServer, Said, ServerValue, Servers};
pub use service::{
    KNOWN_SERVICES, OAuth, Service, ServiceInfo, ServiceTool, Services, SignIn, SignInPage,
    TellPage,
};
pub use settings::{
    AgentSettings, AgentSetup, Budget, Connection, Icons, KeepSecret, OnlineSettings, Provider,
    Secrets, Settings,
};
pub use share::{
    Baggage, Device, DeviceAgent, DeviceInfo, DeviceNow, Invite, Pairing, Role, Scope, Space,
};
pub use shortcut::{Keys, Shortcut, Shortcuts};
pub use skill::{NearbySkill, SavedSkill, SkillFile, SkillHead};
pub use spelling::{Dictionary, Speller, WordHere};
pub use system::{AppInfo, ChangeInfo, CopiedFiles, SavedApp, SystemInfo, WindowInfo};
pub use taking::{
    DOWNLOADS, Handed, Held, READABLE, Takes, Taking, Target, is_table, what_happens,
};
pub use terminal::ShellMode;
pub use typing::{Edit, WAS, merged};
pub use ui::{
    ASK_VIEW, AgentStatus, AnswerWords, ButtonKind, ChartKind, Desktop, FeedRow, GIVING_ROW,
    IconName, Interaction, MenuItem, Notice, Outlined, OutlinedPart, PictureFit, Series,
    TITLE_MENU, TextAlign, TextStyle, Tone, UiNode, WidgetMenu, WindowSign,
};
pub use usage::{CallStatus, LlmCall, Period, Tier, Usage, UsageReport, Used};
pub use version::Version;
