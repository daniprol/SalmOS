//! An app that is a WebAssembly program. SalmOS keeps its model and hands it to each call, as with a Lua
//! app, so agents can read it, and Undo and the next start bring it back.
//!
//! An agent can use such an app like every other one, but it can't change it: there is no code that it
//! could read, and nothing in which a Lua patch could run.

use std::collections::BTreeSet;

use os_core::{
    App, AppInfo, AppState, Around, Capability, Command, IconName, May, Message, MessageFields,
    OsError, ProgramAsk, ProgramCall, ProgramStart, ProgramUpdate, UiNode, language,
};
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::program::{Program, problem};
use crate::kept_view::KeptView;
use crate::lua::app::{add_missing, collect_messages, error_window};
use crate::lua::utc_offset;
use crate::runtime::now_ms;

pub struct WasmApp {
    info: AppInfo,
    may: May,
    messages: Vec<String>,
    fields: MessageFields,
    remember: Vec<String>,
    program: Program,
    /// The model of a new window.
    first: Value,
    model: Value,
    /// The view of this model. Drawing one can be a lot of work, and the OS asks for it often.
    view: KeptView,
}

/// Starts an app and shows its first view once, so that a broken app fails here.
pub fn look(id: &str, bytes: &[u8]) -> Result<WasmApp, OsError> {
    let program = Program::new(bytes)?;
    let start: ProgramStart = ask(&program, ProgramAsk::Start)?;
    if start.may.capabilities.contains(&Capability::Mail) {
        return Err(OsError::Invalid("only the app Mail has the capability `mail`".into()));
    }
    let title = if start.title.trim().is_empty() { id.into() } else { start.title };
    let app = WasmApp {
        info: AppInfo {
            id: id.into(),
            title,
            icon: start.icon.unwrap_or(IconName::File),
            has_card: false,
        },
        may: start.may,
        messages: start.messages,
        fields: start.fields,
        remember: start.remember,
        program,
        first: as_model(start.model)?,
        model: Value::Null,
        view: KeptView::default(),
    };
    let app = WasmApp { model: app.first.clone(), ..app };
    let view = app.ask_view()?;
    app.view.keep(&view);
    Ok(app)
}

impl WasmApp {
    pub fn info(&self) -> AppInfo {
        self.info.clone()
    }

    /// The same app, limited to what is in `most`.
    pub(super) fn limited_to(self, most: &May) -> WasmApp {
        WasmApp { may: self.may.limited_to(most), ..self }
    }

    fn ask_view(&self) -> Result<UiNode, OsError> {
        let view = ask(&self.program, ProgramAsk::View { model: self.model.clone() })?;
        match view {
            UiNode::Window { .. } if !view.contains_os_only() => Ok(view),
            UiNode::Window { .. } => {
                Err(OsError::Denied("only the OS may ask for permission".into()))
            }
            _ => Err(problem("the answer to `view` must be a window")),
        }
    }

    fn try_update(&mut self, message: Message) -> Result<Vec<Command>, OsError> {
        let asked = ProgramAsk::Update { model: self.model.clone(), message };
        let ProgramUpdate { model, commands } = ask(&self.program, asked)?;
        if let Some(command) = commands.iter().find(|command| !is_for_apps(command)) {
            let name = crate::effects::command_name(command);
            return Err(OsError::Denied(format!("only the OS uses the command `{name}`")));
        }
        self.show(as_model(model)?);
        Ok(commands)
    }

    fn show(&mut self, model: Value) {
        self.model = model;
        self.view.forget();
    }
}

/// One call: starts the program, and reads its answer.
fn ask<Answer: DeserializeOwned>(program: &Program, ask: ProgramAsk) -> Result<Answer, OsError> {
    let now_ms = now_ms();
    let around = Around { now_ms, utc_offset: utc_offset(now_ms)?, language: language::spoken() };
    let answer = program.run(serde_json::to_vec(&ProgramCall { ask, around })?)?;
    serde_json::from_slice(&answer).map_err(|error| problem(format!("its answer: {error}")))
}

/// A model is always an object, so that agents can find its fields by name.
fn as_model(model: Value) -> Result<Value, OsError> {
    if model.is_object() { Ok(model) } else { Err(problem("the model must be an object")) }
}

/// The commands that Lua has a word for. The others belong to the apps of SalmOS.
fn is_for_apps(command: &Command) -> bool {
    matches!(
        command,
        Command::ReadFile { .. }
            | Command::WriteFile { .. }
            | Command::OpenDocument { .. }
            | Command::CloseDocument { .. }
            | Command::OpenPath { .. }
            | Command::EditDocument { seen: None, .. }
            | Command::FindInDocument { .. }
            | Command::ReadCells { .. }
            | Command::OutlineDocument { .. }
            | Command::ListDir { .. }
            | Command::FindFiles { .. }
            | Command::DeletePath { .. }
            | Command::RenamePath { .. }
            | Command::MakeFolder { .. }
            | Command::CopyPath { .. }
            | Command::ExportDocument { .. }
            | Command::RunShell { .. }
            | Command::AskAgent { .. }
            | Command::Send { .. }
            | Command::Schedule { .. }
            | Command::UseService { .. }
            | Command::Fetch { .. }
            | Command::Notify { .. }
            | Command::ReportError { .. }
    )
}

impl App for WasmApp {
    fn id(&self) -> &str {
        &self.info.id
    }

    fn title(&self) -> &str {
        &self.info.title
    }

    fn icon(&self) -> IconName {
        self.info.icon
    }

    fn state_json(&self) -> Value {
        self.model.clone()
    }

    fn available_messages(&self) -> Vec<String> {
        let mut messages = BTreeSet::from_iter(self.messages.clone());
        collect_messages(&self.view(), &mut messages);
        messages.into_iter().collect()
    }

    fn message_fields(&self) -> MessageFields {
        self.fields.clone()
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        self.try_update(msg)
            .unwrap_or_else(|error| vec![Command::ReportError { error: error.to_string() }])
    }

    fn view(&self) -> UiNode {
        self.view.get().unwrap_or_else(|| {
            let show = self.ask_view();
            let view = show.unwrap_or_else(|error| error_window(self.title(), &error));
            self.view.keep(&view);
            view
        })
    }

    fn apply_lua_patch(&mut self, _: &str) -> Result<(), OsError> {
        Err(OsError::Invalid(format!(
            "{} is a compiled program, so nobody can change its code here. You can use it with its \
             messages, or make a new app",
            self.info.title
        )))
    }

    fn snapshot(&self) -> AppState {
        AppState { model: self.model.clone(), patches: Vec::new() }
    }

    /// An app that got a new field in a later version finds it in its old windows too.
    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        let mut model = state.model.clone();
        add_missing(&mut model, &self.first, Value::clone);
        self.show(model);
        Ok(())
    }

    fn capabilities(&self) -> Vec<Capability> {
        self.may.capabilities.clone()
    }

    fn services(&self) -> Vec<String> {
        self.may.services.clone()
    }

    fn folders(&self) -> Vec<String> {
        self.may.folders.clone()
    }

    fn sites(&self) -> Vec<String> {
        self.may.sites.clone()
    }

    fn remembers(&self) -> Vec<String> {
        self.remember.clone()
    }
}
