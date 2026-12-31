//! An app written in Lua. Its file looks like this:
//!
//! ```lua
//! app = { id = "counter", title = "Counter", icon = "info", capabilities = {} }
//!
//! function init() return { count = 0 } end
//!
//! function update(m, msg) -- returns the new model and, if needed, a list of commands
//!   if msg.type == "add" then m.count = m.count + 1 end
//!   return m
//! end
//!
//! function view(m)
//!   return Window("Counter", { Text(m.count), Button { id = "add", label = "Add" } })
//! end
//! ```
//!
//! A first line such as `-- may: fs_read` limits what it can do, see [`super::pin`].
//!
//! With `services = { "github.list_issues" }` it can use these tools, see [`crate::services`].
//! With `folders = { "Trips" }` it uses only these folders, and with `sites = { "api.weather.example" }` it
//! gets data from these websites, see [`crate::effects::limits`].
//!
//! - `msg` has `type`, `actor` and the fields of the payload: `value`, `checked`, `index`, `arg`.
//! - `update` may change `m` and return nothing.
//! - The model is plain data that Rust keeps and hands to each call. Anything the app stores in
//!   a global variable is not saved, not undone and not seen by agents.
//! - An app that got a new field in `init` finds it in its old windows too.
//! - Helper functions should be global too, because a patch can't reach a `local` of the file.

use std::collections::{BTreeMap, BTreeSet};

use os_core::{
    App, AppInfo, AppState, CARD, Capability, Command, IconName, May, Message, MessageFields,
    OsError, PartNames, TextStyle, UiNode, translation,
};
use serde::de::{DeserializeOwned, Error};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::pin::limit;
use super::sandbox::Sandbox;
use super::script::Script;
use crate::kept_view::KeptView;

pub struct LuaApp {
    info: AppInfo,
    may: May,
    source: String,
    patches: Vec<String>,
    script: Script,
    /// The model of a new window. It says which fields there are.
    first: Value,
    /// A field that the app took out of the model is `null` in here. In Lua the two are the same,
    /// but a field that is not here at all was not known when the model was saved.
    model: Value,
    /// Which of its views it shows. `None` for the usual one.
    shown: Option<String>,
    kept: KeptView,
}

/// The `app` table. Its `id` only informs the reader: the name in the registry decides.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Manifest {
    title: Option<String>,
    /// One that nobody drew is no reason to refuse an app: then it has the usual one.
    #[serde(deserialize_with = "known_icon")]
    icon: Option<IconName>,
    capabilities: Vec<Capability>,
    /// The tools of outside services that it uses, such as `github.list_issues`.
    services: Vec<String>,
    /// The only folders of the workspace that it uses. Without any, it is the whole workspace.
    folders: Vec<String>,
    /// The websites that it gets data from, such as `api.weather.example`.
    sites: Vec<String>,
    /// Messages that the app understands but no widget sends.
    pub messages: Vec<String>,
    /// For each message the names of its fields, with a few words about them.
    #[serde(deserialize_with = "names")]
    fields: BTreeMap<String, Names>,
    /// Fields of the model that a new window starts with as the last one left them.
    pub remember: Vec<String>,
    /// `false` for an app that shows files, see [`App::undoes_model`].
    undo: Option<bool>,
    /// The views that `view(m, name)` knows, for a second window on the same data.
    views: Vec<String>,
    /// What other windows can show of it, see [`App::parts`]. `view(m, name)` knows these names too.
    #[serde(deserialize_with = "part_names")]
    parts: PartNames,
    /// What it tells others when it happens, see [`App::tells`].
    #[serde(deserialize_with = "events")]
    tells: BTreeMap<String, Names>,
}

/// How long the words about a part can be. Every request to the agent has them.
const MAX_ABOUT_PART: usize = 80;

/// The fields of one message.
#[derive(Default, Deserialize)]
#[serde(transparent)]
struct Names(#[serde(deserialize_with = "names")] BTreeMap<String, String>);

/// A table with names. An empty one in Lua looks like an empty list.
fn names<'de, D: Deserializer<'de>, T: DeserializeOwned>(
    table: D,
) -> Result<BTreeMap<String, T>, D::Error> {
    let table = Value::deserialize(table)?;
    if table.as_array().is_some_and(Vec::is_empty) {
        return Ok(BTreeMap::new());
    }
    serde_json::from_value(table).map_err(|error| D::Error::custom(format!("`fields`: {error}")))
}

fn part_names<'de, D: Deserializer<'de>>(table: D) -> Result<PartNames, D::Error> {
    let Ok(names) = names(Value::deserialize(table)?) else {
        let example = "`parts` says what each part shows: { site = \"the name of a site\" }";
        return Err(D::Error::custom(example));
    };
    Ok(names)
}

fn events<'de, D: Deserializer<'de>>(table: D) -> Result<BTreeMap<String, Names>, D::Error> {
    let Ok(events) = names(Value::deserialize(table)?) else {
        let example = "`tells` has the fields of each event: { failed = { site = \"the name of the site\" } }";
        return Err(D::Error::custom(example));
    };
    Ok(events)
}

fn known_icon<'de, D: Deserializer<'de>>(name: D) -> Result<Option<IconName>, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(name)?).ok())
}

/// Starts an app and shows its first view once, so that a broken app fails here.
pub fn load(id: &str, source: &str) -> Result<LuaApp, OsError> {
    load_with_view(id, source).map(|(app, _)| app)
}

/// The same for a caller that needs the first view too.
pub(crate) fn load_with_view(id: &str, source: &str) -> Result<(LuaApp, UiNode), OsError> {
    let script = Script::build(&file_name(id), source, &[])?;
    script.required("update")?;
    let mut manifest = manifest(&script)?;
    if manifest.capabilities.contains(&Capability::Mail) {
        return Err(OsError::Invalid("only the app Mail has the capability `mail`".into()));
    }
    if manifest.parts.values().any(|about| about.chars().count() > MAX_ABOUT_PART) {
        let problem = format!("the words in `app.parts` have at most {MAX_ABOUT_PART} letters");
        return Err(OsError::Lua(problem));
    }
    let may = May {
        capabilities: std::mem::take(&mut manifest.capabilities),
        services: std::mem::take(&mut manifest.services),
        ..May::default()
    };
    let may = may
        .with_places(&manifest.folders, &manifest.sites)
        .map_err(|problem| OsError::Lua(format!("the `app` table: {problem}")))?;
    let model = script.init()?;
    let view = script.view(&model, None)?;
    for name in manifest.views.iter().chain(manifest.parts.keys()) {
        script.view_named(&model, name)?;
    }
    let app = LuaApp {
        info: AppInfo {
            id: id.into(),
            title: manifest.title.unwrap_or_else(|| id.into()),
            icon: manifest.icon.unwrap_or(IconName::File),
            has_card: manifest.views.iter().any(|name| name == CARD),
            parts: manifest.parts,
            tells: manifest
                .tells
                .into_iter()
                .map(|(event, Names(fields))| (event, fields))
                .collect(),
        },
        may: limit(source, may),
        source: source.into(),
        patches: Vec::new(),
        script,
        first: model.clone(),
        model,
        shown: None,
        kept: KeptView::default(),
    };
    Ok((app, view))
}

fn file_name(id: &str) -> String {
    format!("{id}.lua")
}

pub fn manifest(script: &Script) -> Result<Manifest, OsError> {
    let table = script.global("app")?;
    if table.is_null() {
        return Err(OsError::Lua("the app needs a table `app = { title = \"...\" }`".into()));
    }
    let manifest: Manifest = serde_json::from_value(table)
        .map_err(|error| OsError::Lua(format!("the `app` table: {error}")))?;
    let is_letter = |it: char| it.is_ascii_alphanumeric() || "._-".contains(it);
    match manifest.services.iter().find(|name| !name.chars().all(is_letter)) {
        Some(name) => Err(OsError::Lua(format!("the `app` table: {name:?} is no service"))),
        None => Ok(manifest),
    }
}

/// Adds the fields that only `from` has, each with the value that `value_of` makes of it.
pub(crate) fn add_missing(model: &mut Value, from: &Value, value_of: impl Fn(&Value) -> Value) {
    let (Value::Object(model), Value::Object(from)) = (model, from) else { return };
    for (name, value) in from {
        model.entry(name.as_str()).or_insert_with(|| value_of(value));
    }
}

impl LuaApp {
    pub fn info(&self) -> AppInfo {
        self.info.clone()
    }

    /// The list `app.messages`.
    pub(crate) fn listed_messages(&self) -> Vec<String> {
        manifest(&self.script).map(|manifest| manifest.messages).unwrap_or_default()
    }

    /// Like `update`, for a caller that has to tell a mistake in the code from `cmd.error`.
    pub(crate) fn try_update(&mut self, msg: &Message) -> Result<Vec<Command>, OsError> {
        // Also when nothing in the model changes: the code can remember something beside it.
        self.kept.forget();
        let (mut model, commands) = self.script.update_app(&self.model, msg)?;
        add_missing(&mut model, &self.first, |_| Value::Null);
        self.model = model;
        Ok(commands)
    }

    /// Like `view`, but a mistake is an error and not a window that shows it.
    pub(crate) fn try_view(&self) -> Result<UiNode, OsError> {
        self.show(&self.script, &self.model)
    }

    fn show(&self, script: &Script, model: &Value) -> Result<UiNode, OsError> {
        match &self.shown {
            Some(name) => script.view_named(model, name),
            None => script.view(model, None),
        }
    }

    /// Where the code of the app runs.
    pub(crate) fn sandbox(&self) -> &Sandbox {
        &self.script.sandbox
    }

    /// A window that says what is wrong with the code.
    fn broken(&self, error: &OsError) -> UiNode {
        error_window(&self.info.title, error)
    }

    fn build(&self, patches: &[String]) -> Result<Script, OsError> {
        Script::build(&file_name(&self.info.id), &self.source, patches)
    }

    /// The current model plus the top-level fields that only the patched `init` has, so that
    /// `m.new_field` is not nil after a patch. The app may have removed a field that the old
    /// `init` had as well, so those are left alone.
    fn model_for(&self, patched: &Script) -> Result<Value, OsError> {
        let before = self.script.init()?;
        let mut model = self.model.clone();
        if let (Value::Object(fields), Value::Object(after)) = (&mut model, patched.init()?) {
            for (name, value) in after {
                if before.get(&name).is_none() {
                    fields.entry(name).or_insert(value);
                }
            }
        }
        Ok(model)
    }
}

impl App for LuaApp {
    fn icon(&self) -> IconName {
        self.info.icon
    }

    fn id(&self) -> &str {
        &self.info.id
    }

    fn title(&self) -> &str {
        translation(&self.info.title).unwrap_or(&self.info.title)
    }

    fn code(&self) -> Option<&str> {
        Some(&self.source)
    }

    fn state_json(&self) -> Value {
        let mut model = self.model.clone();
        if let Value::Object(fields) = &mut model {
            fields.retain(|_, value| !value.is_null());
        }
        model
    }

    /// The widgets that are visible now, plus the optional list `app.messages`.
    fn available_messages(&self) -> Vec<String> {
        let mut messages = BTreeSet::from_iter(self.listed_messages());
        collect_messages(&self.view(), &mut messages);
        messages.extend(self.message_fields().into_keys());
        messages.into_iter().collect()
    }

    /// The table `app.fields`.
    fn message_fields(&self) -> MessageFields {
        let fields = manifest(&self.script).map(|manifest| manifest.fields).unwrap_or_default();
        fields.into_iter().map(|(message, Names(fields))| (message, fields)).collect()
    }

    fn tells(&self) -> MessageFields {
        self.info.tells.clone()
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        self.try_update(&msg)
            .unwrap_or_else(|error| vec![Command::ReportError { error: error.to_string() }])
    }

    fn view(&self) -> UiNode {
        if let Some(view) = self.kept.get() {
            return view;
        }
        let meter = self.script.sandbox.meter();
        meter.take_asked_time();
        match self.try_view() {
            Ok(view) => {
                if !meter.take_asked_time() {
                    self.kept.keep(&view);
                }
                view
            }
            Err(error) => self.broken(&error),
        }
    }

    /// The patch runs after the app's file and may redefine its functions. To extend one, keep
    /// the old one: `local old = view; function view(m) local w = old(m) ... return w end`.
    fn apply_lua_patch(&mut self, lua_code: &str) -> Result<(), OsError> {
        let mut patches = self.patches.clone();
        patches.push(lua_code.into());
        let script = self.build(&patches)?;
        script.required("update")?;
        manifest(&script)?;
        let model = self.model_for(&script)?;
        self.show(&script, &model)?;
        self.first = script.init()?;
        self.kept.forget();
        self.script = script;
        self.patches = patches;
        self.model = model;
        Ok(())
    }

    fn snapshot(&self) -> AppState {
        AppState { model: self.model.clone(), patches: self.patches.clone() }
    }

    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        self.kept.forget();
        if state.patches != self.patches {
            let script = self.build(&state.patches)?;
            self.first = script.init()?;
            self.script = script;
            self.patches = state.patches.clone();
        }
        // The history has only the code of some apps.
        let has_model = state.model.as_object().is_none_or(|fields| !fields.is_empty());
        if has_model || self.undoes_model() {
            self.model = state.model.clone();
        }
        add_missing(&mut self.model, &self.first, Value::clone);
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

    /// The list `app.remember`.
    fn remembers(&self) -> Vec<String> {
        manifest(&self.script).map(|manifest| manifest.remember).unwrap_or_default()
    }

    fn undoes_model(&self) -> bool {
        manifest(&self.script).map_or(true, |manifest| manifest.undo != Some(false))
    }

    /// The list `app.views`.
    fn views(&self) -> Option<Vec<String>> {
        Some(manifest(&self.script).map(|manifest| manifest.views).unwrap_or_default())
    }

    /// The view `Card`.
    fn card(&self) -> Option<UiNode> {
        let has_card = self.views().is_some_and(|views| views.iter().any(|name| name == CARD));
        has_card.then(|| {
            let view = self.script.view_named(&self.model, CARD);
            view.unwrap_or_else(|error| self.broken(&error))
        })
    }

    /// The table `app.parts`.
    fn parts(&self) -> PartNames {
        manifest(&self.script).map(|manifest| manifest.parts).unwrap_or_default()
    }

    fn view_as(&mut self, name: &str) -> Result<(), OsError> {
        let is_view = self.views().is_some_and(|views| views.iter().any(|it| it == name));
        if !is_view && !self.parts().contains_key(name) {
            return Err(OsError::Invalid(format!("the app has no view `{name}`")));
        }
        self.kept.forget();
        self.shown = Some(name.into());
        Ok(())
    }
}

/// What an app shows when its `view` has a mistake.
pub(crate) fn error_window(title: &str, error: &OsError) -> UiNode {
    UiNode::Window {
        menus: Vec::new(),
        takes: Vec::new(),
        id: String::new(),
        title: title.into(),
        x: 0,
        y: 0,
        w: 0,
        h: 0,
        modal: false,
        flush: false,
        children: vec![error_text(error)],
    }
}

pub fn error_text(error: &OsError) -> UiNode {
    UiNode::text(error.to_string(), TextStyle::Error)
}

/// The names of the messages that the widgets send.
pub fn collect_messages(node: &UiNode, messages: &mut BTreeSet<String>) {
    // These two have an id but never send a message.
    if !matches!(node, UiNode::Window { .. } | UiNode::Scroll { .. })
        && let Some(name) = node.id().and_then(|id| id.split(':').next())
    {
        messages.insert(name.into());
    }
    if let UiNode::Window { takes, .. } = node {
        let names = takes.iter().filter_map(|takes| takes.id.split(':').next());
        messages.extend(names.map(String::from));
    }
    for item in node.menu_items().filter(|item| !item.id.is_empty()) {
        messages.insert(item.id.split(':').next().unwrap_or_default().into());
    }
    for child in node.children() {
        collect_messages(child, messages);
    }
}
