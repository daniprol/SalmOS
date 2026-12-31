//! The conversation that the person reads: the latest letter open, the older ones as one line each.

use os_core::mail::{Letter, LetterWarning, Person, plain_text};
use os_core::{
    ButtonKind, Command, IconName, MailAction, Message, TextStyle, Tone, UiNode, tr, tr_with,
};

use super::letter::{Shown, view_parts};
use super::list::{name_of, subject};
use super::model::{Model, Next, Notice, Open, Original, Page, mail};
use super::part::open_whole_button;
use crate::apps::file_icon;
use crate::apps::widgets::{dim, note, row, scroll, shorten, spaced, text};

/// How wide the picture of a letter is. Most are made for 600 to 640 pixels.
const ORIGINAL_W: u32 = 640;
/// The start of a letter that is folded.
const MAX_START: usize = 64;

impl Model {
    pub fn view_reader(&self, open: &Open) -> UiNode {
        let last = open.letters.len().saturating_sub(1);
        let mut parts = Vec::new();
        let mut earlier = 0;
        for (at, letter) in open.letters.iter().enumerate() {
            let is_shown = (at == last || letter.unread) != open.turned.contains(&letter.id);
            if !is_shown && self.part.is_some() && !open.shows_earlier {
                earlier += 1;
                continue;
            }
            if !parts.is_empty() {
                parts.push(UiNode::Separator);
            }
            parts.push(if is_shown {
                self.view_letter(open, letter)
            } else {
                self.view_folded(letter)
            });
        }
        if earlier > 0 {
            parts.insert(0, view_earlier(earlier));
        }
        if open.letters.is_empty() {
            parts.push(dim(tr("Getting the letter…")));
        }
        let mut all = vec![self.view_subject(open)];
        all.extend(self.view_summary(open.thread));
        // Each conversation starts at its top.
        all.push(scroll(&format!("reader:{}", open.thread), vec![spaced(12, parts)]));
        spaced(0, all)
    }

    fn view_subject(&self, open: &Open) -> UiNode {
        let close = UiNode::icon_button("close", IconName::Close, tr("Close (Q)"), true);
        let subject = subject(&open.subject);
        match &self.part {
            Some(_) => row(vec![text(subject, TextStyle::Strong), open_whole_button(), close]),
            None => row(vec![text(subject, TextStyle::Heading), close]),
        }
    }

    fn view_folded(&self, letter: &Letter) -> UiNode {
        let start = plain_text(&letter.parts, MAX_START).replace('\n', " ");
        let who = UiNode::Link {
            id: format!("turn:{}", letter.id),
            label: name_of(&letter.from).into(),
            style: TextStyle::Normal,
        };
        let when = note(self.times.short(letter.at_ms));
        spaced(0, vec![row(vec![who, when]), dim(shorten(&start, MAX_START))])
    }

    fn view_letter(&self, open: &Open, letter: &Letter) -> UiNode {
        let name = name_of(&letter.from).to_string();
        let who = match open.letters.len() {
            1 => text(name, TextStyle::Strong),
            _ => UiNode::Link {
                id: format!("turn:{}", letter.id),
                label: name,
                style: TextStyle::Strong,
            },
        };
        let original = open.original.as_ref().filter(|original| original.letter == letter.id);
        let mut head = vec![who, note(self.times.long(letter.at_ms))];
        if letter.has_original && original.is_none() {
            let id = format!("original:{}", letter.id);
            let tip = tr("Show it as it was designed");
            head.push(UiNode::icon_button(&id, IconName::Picture, tip, true));
        }
        let mut parts = vec![spaced(0, vec![row(head), dim(self.who_gets_it(letter))])];
        parts.extend(letter.warnings.iter().map(warning));
        parts.extend(letter.invite.as_ref().map(|invite| self.view_invite(letter.id, invite)));
        match original {
            Some(original) => parts.extend(view_original(letter, original)),
            None => {
                let shown = Shown {
                    letter: letter.id,
                    has_quotes: open.quotes.contains(&letter.id),
                    is_whole: open.whole.contains(&letter.id),
                };
                parts.push(spaced(10, view_parts(&letter.parts, shown)));
            }
        }
        parts.extend(letter.files.iter().enumerate().map(|(at, file)| {
            let id = format!("{}.{at}", letter.id);
            row(vec![
                UiNode::Button {
                    id: format!("open_file:{id}"),
                    label: file.name.clone(),
                    kind: ButtonKind::Normal,
                    disabled: false,
                    icon: Some(file_icon(&file.name, false)),
                    tip: tr("Save it in Downloads and open it").into(),
                    active: false,
                    tone: Tone::Neutral,
                },
                dim(size_in_words(file.size)),
                UiNode::icon_button(
                    &format!("save_file:{id}"),
                    IconName::Save,
                    tr("Save in Downloads"),
                    true,
                ),
            ])
        }));
        parts.extend(letter.reminder.map(|reminder| self.view_reminder(letter, reminder)));
        spaced(10, parts)
    }

    /// Such as `ana@example.org to me, Bea`.
    fn who_gets_it(&self, letter: &Letter) -> String {
        let name = |person: &Person| {
            if self.is_own(person) { tr("me").to_string() } else { name_of(person).to_string() }
        };
        let mut names: Vec<String> = letter.to.iter().chain(&letter.cc).map(name).collect();
        let rest = names.len().saturating_sub(6);
        names.truncate(6);
        let mut names = names.join(", ");
        if rest > 0 {
            names = tr_with("{names} and {count} more", &[("names", &names), ("count", &rest)]);
        }
        let from = &letter.from.address;
        if names.is_empty() {
            return from.clone();
        }
        tr_with("{from} to {names}", &[("from", from), ("names", &names)])
    }

    /// The messages of the reader. `None` for all others.
    pub fn use_reader(&mut self, msg: &Message) -> Option<Vec<Command>> {
        match msg.msg_type.as_str() {
            "earlier" => {
                self.open.as_mut()?.shows_earlier = true;
                return Some(Vec::new());
            }
            "reply" => return Some(self.begin(Next::Reply)),
            "reply_all" => return Some(self.begin(Next::ReplyAll)),
            "forward" => return Some(self.begin(Next::Forward)),
            "remind" => return Some(self.begin(Next::Remind)),
            "stop_waiting" => return Some(self.stop_waiting()),
            "close" => {
                if matches!(self.page, Page::Letters | Page::Write(_)) {
                    self.open = None;
                }
                return Some(self.leave_for(Page::Letters));
            }
            _ => {}
        }
        let (letter, part) = place_of(msg.text("arg")?)?;
        let open = self.open.as_mut()?;
        let turn = |set: &mut std::collections::BTreeSet<i64>| {
            if !set.remove(&letter) {
                set.insert(letter);
            }
        };
        match msg.msg_type.as_str() {
            "turn" => turn(&mut open.turned),
            "quotes" => turn(&mut open.quotes),
            "whole" => turn(&mut open.whole),
            "as_text" => open.original = None,
            "original" => return Some(self.show_original(letter, false)),
            "pictures" => return Some(self.show_original(letter, true)),
            "link" => return Some(self.follow(letter, part)),
            "original_link" => {
                let index = msg.index("index")?;
                let url = open.original.as_ref()?.links.get(index)?.url.clone();
                return Some(self.go_to(&url));
            }
            "open_file" => return Some(self.open_file(letter, part)),
            "save_file" => {
                return Some(vec![mail(MailAction::KeepFile { letter, file: part })]);
            }
            "invite" => return Some(self.answer_invite(letter, part)),
            _ => return None,
        }
        Some(Vec::new())
    }

    fn show_original(&mut self, letter: i64, pictures: bool) -> Vec<Command> {
        let Some(open) = &mut self.open else { return Vec::new() };
        // The text stays until the picture is here.
        open.original = Some(Original {
            letter,
            picture: open
                .original
                .take()
                .and_then(|old| old.picture.filter(|_| old.letter == letter)),
            links: Vec::new(),
            has_pictures: pictures,
        });
        vec![mail(MailAction::Original { letter, width: ORIGINAL_W, pictures })]
    }

    /// Saves a file and opens it when that is done.
    pub fn open_file(&mut self, letter: i64, file: usize) -> Vec<Command> {
        self.opens_file = Some((letter, file));
        vec![mail(MailAction::KeepFile { letter, file })]
    }

    pub fn copy_letter(&mut self) -> Vec<Command> {
        let Some(letter) = self.last_letter() else { return Vec::new() };
        let text = plain_text(&letter.parts, usize::MAX);
        self.notice = Some(Notice::of(tr("The text is on the clipboard")));
        vec![Command::Copy { text }]
    }
}

fn view_earlier(count: usize) -> UiNode {
    let label = match count {
        1 => tr("1 earlier letter").to_string(),
        _ => tr_with("{count} earlier letters", &[("count", &count)]),
    };
    UiNode::Link { id: "earlier".into(), label, style: TextStyle::Normal }
}

fn view_original(letter: &Letter, original: &Original) -> Vec<UiNode> {
    let id = |name: &str| format!("{name}:{}", letter.id);
    let mut tools = vec![UiNode::button(&id("as_text"), tr("Show the text"), ButtonKind::Normal)];
    if !original.links.is_empty() {
        tools.push(UiNode::Menu {
            id: id("original_link"),
            label: tr("Links").into(),
            items: original.links.iter().map(|it| link_in_words(&it.text, &it.url)).collect(),
            icons: Vec::new(),
        });
    }
    let hidden = letter.outside_pictures;
    let hides = hidden > 0 && !original.has_pictures && original.picture.is_some();
    if hides {
        let load = tr("Load the pictures");
        tools.push(UiNode::button(&id("pictures"), load, ButtonKind::Normal));
    }
    let mut parts = vec![row(tools)];
    if hides {
        parts.push(dim(tr(
            "They come from the network, and the sender can see that you opened the letter.",
        )));
    }
    parts.push(match &original.picture {
        Some(picture) => crate::apps::widgets::bitmap(picture.clone(), os_core::PictureFit::Width),
        None => dim(tr("Drawing the letter…")),
    });
    parts
}

/// The address says where a link really goes, so it is always there.
fn link_in_words(text: &str, url: &str) -> String {
    let text = shorten(text.trim(), 40);
    let url = shorten(url, 60);
    if text.is_empty() || url.contains(&text) { url } else { format!("{text}  ({url})") }
}

fn warning(warning: &LetterWarning) -> UiNode {
    let words = match warning {
        LetterWarning::OtherSender { shown, real } => tr_with(
            "The sender calls themselves {shown}, but the letter is from {real}.",
            &[("shown", shown), ("real", real)],
        ),
        LetterWarning::NotFromDomain { domain } => tr_with(
            "Your mail server says that this letter is not really from {domain}.",
            &[("domain", domain)],
        ),
        LetterWarning::OtherReply { address } => {
            tr_with("An answer would go to {address}.", &[("address", address)])
        }
    };
    let icon = UiNode::Icon { id: String::new(), name: IconName::Warning, label: String::new() };
    UiNode::Group {
        label: String::new(),
        children: vec![row(vec![icon, text(words, TextStyle::Strong)])],
    }
}

/// `12.3` is the third part of letter 12, and `12` the first.
fn place_of(arg: &str) -> Option<(i64, usize)> {
    let (letter, part) = arg.split_once('.').unwrap_or((arg, "0"));
    Some((letter.parse().ok()?, part.parse().ok()?))
}

pub fn size_in_words(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..1_000_000 => format!("{} kB", bytes / 1_000),
        _ => format!("{:.1} MB", bytes as f64 / 1_000_000.0),
    }
}
