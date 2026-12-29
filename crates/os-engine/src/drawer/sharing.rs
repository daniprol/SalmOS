//! Apps from somebody else and for somebody else, as packages. See [`os_core::package`].

use std::collections::BTreeMap;

use os_core::package::{ENDING, MANIFEST};
use os_core::{
    Actor, Capability, Command, Installed, May, Message, OsError, Package, PackageKind,
    PackageSource, PackedFile, PeerMessage, SavedApp, Source, TalkKind, Version, tr, tr_with,
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::shelf::{Head, read, read_tags};
use crate::apps::DRAWER_ID;
use crate::desktop::text;
use crate::effects::Request;
use crate::history::Author;
use crate::lua::pin::{pin, unpin};
use crate::origin::add_all;
use crate::runtime::{Cause, Runtime};
use crate::wasm::packages::{COMPILED_ENTRY, packed, program_in};

/// Where exported apps go in the workspace.
const EXPORTS: &str = "apps";
/// For an app that was never a package before.
const FIRST_VERSION: &str = "1.0";

/// What an app of this package may do. It says that itself, and its package can only allow less.
pub(crate) fn limited(package: &Package, may: May) -> May {
    if package.has_manifest() { may.limited_to(&package.may) } else { may }
}

/// A part of a message that only the drawer sends.
pub(crate) fn part<T: DeserializeOwned>(message: &Message, name: &str) -> Result<T, OsError> {
    Ok(serde_json::from_value(message.payload[name].clone())?)
}

/// Where the files of an app go that belong into a repository.
pub(crate) fn package_folder(id: &str) -> String {
    format!("{EXPORTS}/{id}")
}

/// What the person wrote about an app that they publish.
fn describe(package: &mut Package, message: &Message) {
    let Package { version, about, news, tags, .. } = package;
    for (name, field) in [("version", version), ("about", about), ("news", news)] {
        if let Some(words) = message.text(name) {
            *field = words.into();
        }
    }
    if let Some(tag) = message.text("tag").filter(|tag| !tags.iter().any(|known| known == tag)) {
        tags.insert(0, tag.into());
    }
}

impl Runtime {
    /// `os.import_app`: keeps an app that the person has looked at. The message carries the package
    /// itself, because there could be another one by now. It never gets more abilities than it has now,
    /// and it is somebody else's text for an agent.
    ///
    /// Another version of an app that is in the drawer takes its place. Two folders of one repository are two
    /// apps.
    pub(crate) fn import_app(&mut self, message: &Message) -> Result<(), OsError> {
        let package: Package = part(message, "package")?;
        let source: PackageSource = part(message, "source")?;
        let code = self.code_in(&package)?;
        let (head, code) = read(&code);
        if let Some(id) = self.drawer.with_shared_code(code).map(String::from) {
            let is_new = self.drawer.source(&id).is_some_and(|known| {
                // It came from a friend or in a file, and now from where its versions are.
                known.page().is_none() && source.page().is_some()
                    || known.is_same_app(&source) && *known != source
            });
            if is_new && package.has_manifest() {
                return self.take_version(message, &id);
            }
            return Err(OsError::Invalid(tr_with(
                "the drawer has this app already, as `{id}`",
                &[("id", &id)],
            )));
        }
        let gives_way =
            |app: &&SavedApp| app.installed.as_ref().is_some_and(|it| it.gives_way_to(&source));
        let old = self.drawer.apps().find(gives_way).map(|app| app.info.id.clone());
        if let Some(id) = old.filter(|_| package.has_manifest()) {
            return self.take_version(message, &id);
        }
        let (title, may) = self.check_app(&package.name, code)?;
        let id = self.free_app_id(match &source {
            _ if package.has_manifest() => &package.id,
            PackageSource::File { .. } => &package.name,
            // The end of a link often says nothing, such as `raw`.
            _ => &title,
        });
        let tags =
            if package.has_manifest() { package.tags.join(",") } else { head.tags.join(",") };
        let installed = package.has_manifest().then(|| Installed {
            id: package.id.clone(),
            version: package.version.clone(),
            about: package.about.clone(),
            source: source.clone(),
            needs: package.needs.clone(),
            asks: package.may.clone(),
            is_changed: false,
            skipped: String::new(),
        });
        let head = Head { tags: read_tags(&tags), installed, ..Head::default() };
        let text = head.above(&pin(code, &limited(&package, may)));
        let label = tr_with("Imported {title}", &[("title", &title)]);
        self.put_in_drawer(message, &id, Some(text), label)?;
        self.mark_shared_app(&id, &source);
        match package.data {
            Some(Value::Object(fields)) => self.memory.write(&id, fields),
            _ => Ok(()),
        }
    }

    /// `os.try_app`: opens the app of a package without keeping it. It has practice files and the data of the
    /// package, see [`crate::builds::trial`].
    pub(crate) fn try_app(&mut self, message: &Message) -> Result<(), OsError> {
        let package: Package = part(message, "package")?;
        let source: PackageSource = part(message, "source")?;
        let code = self.code_in(&package)?;
        let sources = self.marks_of_package(&source);
        self.open_trial(read(&code).1, package.data.as_ref(), &sources)
    }

    /// The code of the app in a package. A program is kept before that, because its code only names it.
    pub(crate) fn code_in(&self, package: &Package) -> Result<String, OsError> {
        package.fits()?;
        let none = || OsError::Invalid(tr("there is no app in it").into());
        if package.kind != PackageKind::App {
            return Err(none());
        }
        match program_in(package) {
            Some(program) => self.drawer.programs().keep(&program?),
            None => package.code().map(String::from).ok_or_else(none),
        }
    }

    /// Everything in the app is from there, for an agent.
    pub(crate) fn marks_of_package(&self, source: &PackageSource) -> Vec<Source> {
        let mut sources = vec![source.mark()];
        if let PackageSource::File { path } = source {
            // It may have come from a website before.
            add_all(&mut sources, self.foreign_file(path));
        }
        sources
    }

    pub(super) fn mark_shared_app(&mut self, id: &str, source: &PackageSource) {
        self.mark_app(id, &self.marks_of_package(source));
        // The history has its code from now on.
        self.mark_reports();
    }

    /// `os.export_app`: writes a package with a saved app to the workspace, as if the window had done it.
    /// With `with_data`, what the app remembers goes with it. With `as_folder`, it is a folder for a
    /// repository, and never has data.
    pub(crate) fn export_app(&mut self, message: &Message) -> Result<(), OsError> {
        let id = self.saved_app(message)?.0;
        let mut package = self.package_of(message)?;
        if message.payload["as_folder"] == true {
            describe(&mut package, message);
            let folder = package_folder(&id);
            // Only text can be a file of its own. A program stays in the manifest.
            if let Some(PackedFile::Text(code)) = package.files.get(&package.entry).cloned() {
                package.files.clear();
                self.write_export(message, &id, format!("{folder}/{}", package.entry), code)?;
            }
            let manifest = format!("{folder}/{MANIFEST}");
            return self.write_export(message, &id, manifest, package.to_file()?);
        }
        self.write_export(message, &id, format!("{EXPORTS}/{id}{ENDING}"), package.to_file()?)
    }

    /// `os.send_app`: sends a saved app to a contact, see [`crate::people`]. With `with_data`, what the app
    /// remembers goes with it.
    pub(crate) fn send_app(&mut self, message: &Message) -> Result<(), OsError> {
        let package = Box::new(self.package_of(message)?);
        self.tell_person(text(message, "person")?, PeerMessage::Package { package })
    }

    /// `os.look_at_gift`: shows what a contact sent in the drawer. The message has only its number, so nothing
    /// else can look as if it were from them.
    pub(crate) fn look_at_gift(&mut self, message: &Message, by: &Author) -> Result<(), OsError> {
        let talk = self.circle.talk(text(message, "talk")?).filter(|it| !it.from_me);
        let gift = talk.and_then(|talk| match &talk.what {
            TalkKind::Gave { package } => {
                let handle = self.circle.contact(&talk.with)?.card.handle.clone();
                Some(json!({ "package": package, "source": PackageSource::Person { handle } }))
            }
            _ => None,
        });
        let gift = gift.ok_or_else(|| OsError::Invalid(tr("it is not there any more").into()))?;
        let payload = json!({ "app": DRAWER_ID, "reuse": true });
        self.open(&Message { payload, ..message.clone() }, by)?;
        if let Some(window) = self.windows.front().map(|it| it.id.clone()) {
            let given = Message::new(Actor::System, window, "package_given", gift);
            self.enqueue(given, Cause::Action(by.run.clone()));
        }
        Ok(())
    }

    /// The saved app that a message names, ready for somebody else.
    fn package_of(&mut self, message: &Message) -> Result<Package, OsError> {
        let (id, title) = self.saved_app(message)?;
        let (head, code) = read(self.drawer.text(&id).unwrap_or_default());
        let checked = self.check_app(&id, code);
        // One that doesn't start is written too, because somebody else may be able to repair it. But it
        // isn't for everybody.
        let is_published = message.text("about").is_some();
        let mut may = if is_published { checked?.1 } else { checked.unwrap_or_default().1 };
        // Which websites the person added is their own business.
        let asks = self.drawer.apps().find(|app| app.info.id == id).map(|app| &app.asks);
        may.sites.retain(|site| asks.is_some_and(|asks| asks.sites.contains(site)));
        let code = unpin(code).to_string();
        let program = self.drawer.programs().read(&code).transpose()?;
        let (entry, file) = match &program {
            Some(program) => (COMPILED_ENTRY, packed(program)),
            None => (PackageKind::App.usual_entry(), PackedFile::Text(code)),
        };
        let known = head.installed;
        // Nobody knows which older ones could use it too. An author can write a lower number.
        let needs = match known.as_ref().filter(|it| !it.is_changed) {
            Some(installed) => installed.needs.clone(),
            None => Version::own().to_string(),
        };
        let mut package = Package {
            id: known.as_ref().map_or_else(|| id.clone(), |it| it.id.clone()),
            name: title,
            version: known.as_ref().map_or_else(|| FIRST_VERSION.into(), |it| it.version.clone()),
            about: known.map(|it| it.about).unwrap_or_default(),
            icon: self.drawer.apps().find(|app| app.info.id == id).map(|app| app.info.icon),
            needs,
            may,
            tags: head.tags,
            files: BTreeMap::from([(entry.into(), file)]),
            entry: entry.into(),
            ..Package::default()
        };
        if message.payload["with_data"] == true && message.payload["as_folder"] != true {
            if let Some(window) = self.window_with_memory(&id) {
                self.save_memory(&window)?;
            }
            package.data = self.memory.read(&id)?;
        }
        Ok(package)
    }

    fn write_export(
        &mut self,
        message: &Message,
        app: &str,
        path: String,
        content: String,
    ) -> Result<(), OsError> {
        self.mark_exported(app, &path);
        self.submit(
            Request {
                actor: message.actor.clone(),
                window_id: message.window_id.clone(),
                command: Command::WriteFile { path, content },
                code_was_patched: false,
                step: None,
                ticket: None,
            },
            &[Capability::FsWrite],
        );
        Ok(())
    }
}
