//! How the website shows an app, a category and what an app may do.

use os_core::online::Search;
use os_core::package::Address;
use os_core::{IconName, Listing, May, PackageKind};
use serde_json::json;

use crate::apps::name_of;

/// A category of Agora: its name, what it finds, its icon, its color and the color of the letters on it.
pub type Known = (&'static str, Finds, &'static str, &'static str, &'static str);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Finds {
    Tag(&'static str),
    Kind(PackageKind),
}

const INK: &str = "#123a38";

/// An app is in a category when it has its tag. docs/reference/server.md lists them for authors.
pub const CATEGORIES: &[Known] = &[
    ("Travel", Finds::Tag("travel"), "globe", "#8fc3d6", INK),
    ("Home", Finds::Tag("home"), "home", "#f6b79f", INK),
    ("Work", Finds::Tag("work"), "todo", "#c3dba6", INK),
    ("Learning", Finds::Tag("learning"), "notes", "#d3c3e8", INK),
    ("Money", Finds::Tag("money"), "chart", "#f1d48c", INK),
    ("Games", Finds::Tag("games"), "shapes", "#b6c8ea", INK),
    ("Themes", Finds::Kind(PackageKind::Theme), "palette", "#2f6f80", "#eefafd"),
    ("Skills", Finds::Kind(PackageKind::Skill), "skill", "#c9c4a0", INK),
    ("Workspaces", Finds::Kind(PackageKind::Space), "apps", "#a5d6c8", INK),
];

/// What comes with SalmOS: name, what it is good for, icon, and the colors that it has on the desktop.
pub const BUILT_IN: &[(&str, &str, &str, &str, &str)] = &[
    ("Browser", "The web, for you and for your agent", "globe", "#8fc3d6", "#0f3342"),
    ("Mail", "All your mailboxes, with the keyboard", "mail", "#f6c0b0", "#54200f"),
    ("SalmIRC", "Chat on the servers of IRC", "chat", "#d8c7e6", "#3a2150"),
    ("Files", "Your folder, with a bin that gives everything back", "folder", "#ff8d72", "#4a160b"),
    ("Terminal", "A real one, with programs in full screen", "terminal", "#23514e", "#eafaf5"),
    ("Notes", "Plain text, saved while you write", "notes", "#f3dcb2", "#4b3712"),
    ("Agents", "What each agent does now, and what it did", "agent", "#ff8066", "#4a160b"),
    ("Scheduled", "Requests that run at their time", "calendar", "#f3a48c", "#4a160b"),
];

/// Some of the themes, and their pictures in `site/static`.
pub const LOOKS: &[(&str, &str)] = &[
    ("macOS", "macos"),
    ("Manga", "manga"),
    ("Windows XP", "winxp"),
    ("Pop", "pop"),
    ("KDE", "kde"),
    ("Windows 95", "win95"),
];

pub struct Category {
    pub name: String,
    pub link: String,
    pub icon: &'static str,
    pub color: &'static str,
    pub ink: &'static str,
    pub count: usize,
    finds: Option<Finds>,
}

impl Category {
    pub fn new(&(name, finds, icon, color, ink): &Known) -> Self {
        let link = match finds {
            Finds::Tag(tag) => format!("/agora?tag={tag}"),
            Finds::Kind(kind) => format!("/agora?kind={}", name_of(kind)),
        };
        Category { name: name.into(), link, icon, color, ink, count: 0, finds: Some(finds) }
    }

    /// Any tag of an app, also one that is no category.
    pub fn of_tag(tag: &str) -> Self {
        let tag = tag.trim().to_lowercase();
        let known = CATEGORIES.iter().find(|it| matches!(it.1, Finds::Tag(known) if known == tag));
        known.map(Category::new).unwrap_or_else(|| Category {
            link: format!("/agora?tag={}", encoded(&tag)),
            name: tag,
            icon: "tag",
            color: "#9fc9d0",
            ink: INK,
            count: 0,
            finds: None,
        })
    }

    pub fn has(&self, app: &Listing) -> bool {
        match self.finds {
            Some(Finds::Tag(tag)) => {
                app.package.tags.iter().any(|it| it.trim().eq_ignore_ascii_case(tag))
            }
            Some(Finds::Kind(kind)) => app.package.kind == kind,
            None => false,
        }
    }
}

/// The category that a search is about.
pub fn category_of(search: &Search) -> Option<Category> {
    if !search.tag.trim().is_empty() {
        return Some(Category::of_tag(&search.tag));
    }
    let kind = search.kind?;
    CATEGORIES.iter().find(|it| it.1 == Finds::Kind(kind)).map(Category::new)
}

/// An app in a list.
pub struct Card {
    pub name: String,
    pub about: String,
    pub owner: String,
    pub link: String,
    pub icon: String,
    pub color: &'static str,
    pub ink: &'static str,
    /// How many people use it, in words.
    pub used: String,
    /// SalmOS checked exactly this version.
    pub is_checked: bool,
}

impl Card {
    pub fn new(app: &Listing) -> Self {
        let address = Address::read(&app.repo);
        let mut all = CATEGORIES.iter().map(Category::new);
        let category = all.find(|it| it.has(app));
        let usual = category.as_ref().map_or("shapes", |it| it.icon);
        let (color, ink) = category.map_or(("#9fc9d0", INK), |it| (it.color, it.ink));
        Card {
            name: app.package.name.clone(),
            about: app.package.short_about().into(),
            owner: app.repo.split('/').next().unwrap_or_default().into(),
            link: format!("/agora/{}", address.map_or_else(|| app.repo.clone(), |it| it.place())),
            icon: app.package.icon.map_or_else(|| usual.into(), icon_name),
            color,
            ink,
            is_checked: app.checked_ms.is_some(),
            used: match app.used {
                0 => "New".into(),
                1 => "1 uses it".into(),
                used => format!("{used} use it"),
            },
        }
    }
}

/// The id of the icon in `site/static/icons.svg`.
fn icon_name(icon: IconName) -> String {
    json!(icon).as_str().unwrap_or("shapes").into()
}

/// Something that an app may do, and where, or when it asks.
#[derive(Debug, PartialEq)]
pub struct Limit {
    pub what: String,
    pub how: String,
}

pub fn limits(may: &May) -> Vec<Limit> {
    let line = |what: &str, how: &str| Limit { what: what.into(), how: how.into() };
    let words = json!(may);
    let words = words.as_array().into_iter().flatten().filter_map(|it| it.as_str());
    let (folders, others): (Vec<&str>, Vec<&str>) =
        words.partition(|word| word.starts_with("folder:"));
    let folders: Vec<&str> = folders.iter().filter_map(|it| it.strip_prefix("folder:")).collect();
    let only = format!("Only in {}", folders.join(", "));
    let place =
        |usual: &'static str| if folders.is_empty() { usual.to_string() } else { only.clone() };
    let mut found: Vec<Limit> = others
        .into_iter()
        .map(|word| match word {
            "fs_read" => line("Read files", &place("In your SalmOS folder")),
            "fs_write" => line("Write files", &place("Asks you before it overwrites one")),
            "fs_delete" => line("Delete files", "Asks you first"),
            "shell" => line("Run commands", "Asks you each time"),
            "ask_agent" => line("Ask your agent", "Says that the app is asking"),
            "desktop" => line("Open and move windows", ""),
            "web" => line("Open web pages", "Asks you first"),
            other => match other.strip_prefix("site:") {
                Some("*") => {
                    line("Get data from websites that you add", "Asks you about each new one")
                }
                Some(site) => line("Get data from a website", site),
                None => line(&format!("Use {other}"), "Asks you first"),
            },
        })
        .collect();
    if found.is_empty() {
        found.push(line("Nothing outside of its own window", ""));
    }
    found
}

/// How long ago something was, in words.
pub fn ago(at_ms: u64, now_ms: u64) -> String {
    let days = now_ms.saturating_sub(at_ms) / (24 * 60 * 60 * 1000);
    match days {
        0 => "today".into(),
        1 => "yesterday".into(),
        2..=59 => format!("{days} days ago"),
        60..=729 => format!("{} months ago", days / 30),
        _ => format!("{} years ago", days / 365),
    }
}

/// A text as a value in an address.
fn encoded(text: &str) -> String {
    let plain = |byte: &u8| byte.is_ascii_alphanumeric() || b"-_.".contains(byte);
    let one =
        |byte: u8| if plain(&byte) { char::from(byte).to_string() } else { format!("%{byte:02X}") };
    text.bytes().map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_read_what_an_app_may_do() {
        let may = |words| limits(&serde_json::from_value(words).unwrap());
        let lines = |words| {
            may(words).into_iter().map(|it| format!("{}: {}", it.what, it.how)).collect::<Vec<_>>()
        };
        assert_eq!(
            lines(json!(["fs_write", "folder:trips", "site:api.example", "site:*"])),
            [
                "Write files: Only in trips",
                "Get data from a website: api.example",
                "Get data from websites that you add: Asks you about each new one"
            ]
        );
        assert_eq!(lines(json!([])), ["Nothing outside of its own window: "]);
    }

    #[test]
    fn a_tag_is_safe_in_an_address() {
        assert_eq!(Category::of_tag(" Travel ").link, "/agora?tag=travel");
        assert_eq!(Category::of_tag("a&b ñ").link, "/agora?tag=a%26b%20%C3%B1");
    }

    #[test]
    fn times_are_words() {
        let day = 24 * 60 * 60 * 1000;
        let words =
            [0, day, 3 * day, 100 * day, 800 * day].map(|it| ago(1000 * day - it, 1000 * day));
        assert_eq!(words, ["today", "yesterday", "3 days ago", "3 months ago", "2 years ago"]);
    }

    #[test]
    fn every_icon_of_an_app_is_in_the_file() {
        let icons = include_str!("../../site/static/icons.svg");
        for icon in [IconName::Globe, IconName::ZoomIn, IconName::Salmos, IconName::ReplyAll] {
            assert!(icons.contains(&format!("id=\"{}\"", icon_name(icon))), "{icon:?}");
        }
        for category in CATEGORIES {
            assert!(icons.contains(&format!("id=\"{}\"", category.2)), "{}", category.2);
        }
    }
}
