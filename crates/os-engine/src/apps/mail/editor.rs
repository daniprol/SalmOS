//! The page where the person writes a letter.

use os_core::{
    ButtonKind, Command, IconName, MailAction, Message, TextStyle, Tone, UiNode, tr, tr_with,
};

use super::files::{ATTACH_FILES, FilePicker};
use super::model::{Model, Page, mail};
use super::reader::size_in_words;
use super::writing::Writing;
use crate::apps::file_icon;
use crate::apps::widgets::{checkbox, dim, input, row, spaced, text};
use crate::question::capitalized;

/// The least height of the letter. It gets all the space that is left.
const ROWS: u16 = 8;
/// The same in a part, where the letter that it answers shows too.
const SMALL_ROWS: u16 = 5;

impl Model {
    pub fn view_editor(&self, writing: &Writing) -> UiNode {
        let draft = &writing.draft;
        let title = match (draft.answers, draft.forwards) {
            (Some(_), _) => tr("Answer"),
            (_, Some(_)) => tr("letter|Forward"),
            _ => tr("New letter"),
        };
        let by_agent = tr("The agent wrote this. Read it before you send it.");
        // The letter that it answers is right above, and there is less room.
        let is_small = self.part.is_some() && draft.answers.is_some();
        let title = match (is_small, draft.by_agent) {
            (true, true) => text(by_agent, TextStyle::Strong),
            (true, false) => text(title, TextStyle::Strong),
            (false, _) => text(title, TextStyle::Heading),
        };
        let close = tr("Close. It stays in Drafts");
        let close = UiNode::icon_button("close_draft", IconName::Close, close, true);
        let mut parts = vec![row(vec![title, close])];
        if draft.by_agent && !is_small {
            parts.push(text(by_agent, TextStyle::Strong));
        }
        if !draft.problem.is_empty() {
            parts.push(text(capitalized(&draft.problem), TextStyle::Error));
        }
        if self.accounts.len() > 1 {
            let options = self.accounts.iter().map(|it| it.account.address.clone()).collect();
            let is_it = |it: &os_core::mail::AccountStatus| it.account.id == draft.account;
            let selected_index = self.accounts.iter().position(is_it).unwrap_or(0);
            parts.push(row(vec![
                dim(tr("From")),
                UiNode::Select { id: "from".into(), options, selected_index },
            ]));
        }
        let mut to = vec![writing.line("to", &draft.to, tr("To"))];
        // What stands there shows, whoever wrote it.
        let shows_copies = writing.shows_copies || !draft.cc.is_empty() || !draft.bcc.is_empty();
        if !shows_copies {
            let label = tr("Copies");
            to.push(UiNode::button("copies", label, ButtonKind::Plain));
        }
        parts.push(row(to));
        parts.extend(writing.finding.view("to"));
        if shows_copies {
            parts.push(writing.line("cc", &draft.cc, tr("Cc: a copy that everybody sees")));
            parts.extend(writing.finding.view("cc"));
            parts.push(writing.line("bcc", &draft.bcc, tr("Bcc: a copy that nobody sees")));
            parts.extend(writing.finding.view("bcc"));
        }
        if !is_small {
            parts.push(input("subject", &draft.subject, tr("Subject")));
        }
        let mut body = input("body", &draft.body, tr("Write your letter"));
        if let UiNode::Input { rows, plain, .. } = &mut body {
            (*rows, *plain) = (if is_small { SMALL_ROWS } else { ROWS }, true);
        }
        parts.push(body);
        if draft.answers.is_some() && !is_small {
            let label = tr("Put the older letter below");
            parts.push(checkbox("with_original", label, draft.with_original));
        } else if draft.forwards.is_some() {
            parts.push(dim(tr("The forwarded letter goes below your text.")));
        }
        parts.extend(draft.files.iter().enumerate().map(|(at, file)| {
            row(vec![
                UiNode::Icon {
                    id: String::new(),
                    name: file_icon(&file.name, false),
                    label: file.name.clone(),
                },
                dim(size_in_words(file.size)),
                UiNode::icon_button(
                    &format!("detach:{at}"),
                    IconName::Close,
                    tr("Take this file out"),
                    true,
                ),
            ])
        }));
        parts.extend(writing.files.iter().flat_map(view_picker));
        parts.push(self.view_send(writing));
        parts.extend(self.explain_silence(writing));
        spaced(6, parts)
    }

    fn view_send(&self, writing: &Writing) -> UiNode {
        let label = if writing.doubt.is_some() { tr("Send anyway") } else { tr("Send") };
        let times = self.times.choices().into_iter().map(|later| self.times.in_words(later));
        let another = ["-", tr("Another time…")].map(String::from);
        let mut parts = vec![
            UiNode::Button {
                id: "send".into(),
                label: label.into(),
                kind: ButtonKind::Primary,
                disabled: false,
                icon: Some(IconName::Send),
                tip: tr("You can take it back for some seconds").into(),
                active: false,
                tone: Tone::Neutral,
            },
            UiNode::Menu {
                id: "send_later".into(),
                label: tr("Later").into(),
                items: times.chain(another).collect(),
                icons: Vec::new(),
            },
            self.view_if_silent(writing),
            UiNode::icon_button("attach", IconName::Attach, tr("Add a file"), true),
            UiNode::icon_button("throw_away", IconName::Trash, tr("Throw it away"), true),
        ];
        parts.extend(writing.doubt.iter().map(|doubt| text(doubt.text.clone(), TextStyle::Error)));
        row(parts)
    }

    pub fn use_editor(&mut self, msg: &Message) -> Vec<Command> {
        let index = msg.index("index");
        match msg.msg_type.as_str() {
            "to" | "cc" | "bcc" => return self.use_line(msg),
            "people" => return self.take_person(index),
            "send" => return self.send_now(),
            "send_later" => return self.send_later(index.unwrap_or(usize::MAX)),
            "if_silent" => return self.use_if_silent(msg),
            "throw_away" => return self.throw_away(),
            ATTACH_FILES => return self.attach_brought(msg),
            "find_file" => return self.look_for_files(msg),
            "close_draft" => return self.leave_for(Page::Letters),
            _ => {}
        }
        let account = index.and_then(|index| self.accounts.get(index));
        let account = account.map(|it| it.account.id.clone());
        let is_guest = self.is_guest;
        let Some(writing) = self.writing() else { return Vec::new() };
        match msg.msg_type.as_str() {
            "subject" | "body" => {
                let Some(value) = msg.text("value") else { return Vec::new() };
                let is_body = msg.msg_type == "body";
                let draft = &mut writing.draft;
                let text = if is_body { &mut draft.body } else { &mut draft.subject };
                // Ctrl+Enter
                let sends = is_body && msg.payload["submit"] == true;
                if sends && text == value {
                    return self.send_now();
                }
                *text = value.into();
                // Whoever writes on has read it.
                writing.draft.by_agent &= is_guest;
                (writing.doubt, writing.finding.people) = (None, Vec::new());
                if sends {
                    return self.send_now();
                }
            }
            "from" => writing.draft.account = account.unwrap_or_default(),
            "with_original" => writing.draft.with_original = msg.payload["checked"] == true,
            "copies" => {
                writing.shows_copies = true;
                return Vec::new();
            }
            "attach" => {
                writing.files = match writing.files {
                    Some(_) => None,
                    None => Some(FilePicker::default()),
                };
                return Vec::new();
            }
            "file" => {
                let picker = writing.files.as_ref();
                let path = picker.zip(index).and_then(|(it, index)| it.paths.get(index).cloned());
                return path.map_or(Vec::new(), |path| self.attach(&[path]));
            }
            "detach" => {
                let file = msg.text("arg").and_then(|at| at.parse().ok());
                let draft = writing.draft.id;
                let detach = file.map(|file| mail(MailAction::DetachFile { draft, file }));
                return detach.into_iter().collect();
            }
            _ => return Vec::new(),
        }
        writing.save()
    }

    /// After a doubt it still leaves when the person wanted it to.
    fn send_now(&mut self) -> Vec<Command> {
        let doubt = self.writing().and_then(|writing| writing.doubt.as_ref());
        let at_ms = doubt.map_or(0, |doubt| doubt.at_ms);
        self.send(at_ms)
    }
}

impl Writing {
    /// A line for people. While there is somebody to choose, the arrows and Tab choose.
    fn line(&self, id: &str, value: &str, example: &str) -> UiNode {
        let mut line = input(id, value, example);
        if let UiNode::Input { keys, .. } = &mut line {
            *keys = self.finding.line == id && !self.finding.people.is_empty();
        }
        line
    }
}

fn view_picker(picker: &FilePicker) -> Vec<UiNode> {
    let mut parts = vec![input("find_file", &picker.words, tr("The name of a file in SalmOS"))];
    if !picker.paths.is_empty() {
        let name = |path: &String| path.rsplit('/').next().unwrap_or(path).to_string();
        parts.push(UiNode::List {
            depths: Vec::new(),
            id: "file".into(),
            items: picker.paths.iter().map(name).collect(),
            icons: picker.paths.iter().map(|path| file_icon(&name(path), false)).collect(),
            notes: picker.paths.iter().map(|path| folder_of(path)).collect(),
            selected_index: None,
            selected: None,
            drops: Vec::new(),
            gives: Vec::new(),
            tones: Vec::new(),
        });
    } else if !picker.words.trim().is_empty() && picker.answered == picker.words {
        parts.push(dim(tr_with("No file is called {name}", &[("name", &picker.words.trim())])));
    }
    parts
}

fn folder_of(path: &str) -> String {
    path.rsplit_once('/').map(|(folder, _)| folder.to_string()).unwrap_or_default()
}
