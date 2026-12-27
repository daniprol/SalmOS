//! A web page as data, and what can be done with it. An adapter reads pages with a real browser
//! that nobody sees, and the Browser app shows them with SalmOS widgets.
//!
//! Everything in a [`Page`] comes from the internet. It is only ever shown as text, never used as
//! the name of a message or as an instruction.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::OsError;
pub use crate::picture::Picture;
use crate::shortcut::Keys;

/// The browser behind the windows: carries out one action in the page of a window, and returns
/// what the window shows then. The last value is the scale of the desktop in percent, so that pictures of
/// the page are as sharp as the screen. It can take seconds, so it is called on a background thread.
pub type Browser = Arc<dyn Fn(&str, &PageAction, u16) -> Result<Browsed, OsError> + Send + Sync>;

/// Gets the text at an address, for an app that may use these websites and no others. It can take
/// seconds, so it is called on a background thread.
pub type Fetcher = Arc<dyn Fn(&str, &[String]) -> Result<Fetched, OsError> + Send + Sync>;

#[derive(Debug, Clone, PartialEq)]
pub enum Fetched {
    Text(String),
    /// The answer is at this address, where the app may not get it. Nobody went there.
    Moved {
        address: String,
        site: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Browsed {
    Page(Page),
    Picture(Look),
    /// There is no program on this computer that can load pages, or none that works.
    NoBrowser {
        /// Why the one that is there did not start. Empty when there is none.
        problem: String,
        /// The command that installs one here. Empty when nobody knows it.
        install: String,
    },
    /// The window was closed.
    Nothing,
}

/// What a page looks like now, in the size of its window. At a scale of 200% it has twice the pixels.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Look {
    pub picture: Picture,
    /// Another page is on its way.
    pub loading: bool,
    /// The words of a dialog that the page wanted to show.
    pub said: String,
}

/// What the person does with their own hands on the picture of a page. Places are pixels of the
/// picture. The words can be a password, so nothing may remember them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Touch {
    /// The mouse button goes down. `clicks` is 2 for the second one of a double click.
    Press {
        x: i32,
        y: i32,
        clicks: u8,
    },
    /// The mouse moves while its button is down.
    Drag {
        x: i32,
        y: i32,
    },
    Release {
        x: i32,
        y: i32,
    },
    /// Positive is down.
    Wheel {
        x: i32,
        y: i32,
        dy: i32,
    },
    Text(String),
    Key(Keys),
    /// The picture has this much space now.
    Size {
        w: u32,
        h: u32,
    },
}

/// A section of a page. Long pages have more than one.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Page {
    pub url: String,
    pub title: String,
    /// Why there is no page at this address, in words. Empty when there is one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub problem: String,
    /// The browser's own name for this visit. It changes whenever another page loads, so that a
    /// click that was meant for this page never lands on another one.
    pub visit: String,
    /// The position of this section, from 0.
    pub section: usize,
    pub sections: usize,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    /// The names of all tabs of the window. One that is new has none yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tabs: Vec<String>,
    /// The position of the tab with this page. It is empty when it has no address.
    #[serde(default)]
    pub tab: usize,
    pub parts: Vec<PagePart>,
    /// What the site offers to agents (WebMCP).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<PageTool>,
}

impl Page {
    /// The words of the link with this node, wherever on the page it is.
    pub fn link(&self, node: u64) -> Option<&Words> {
        let words = self.parts.iter().flat_map(|part| match part {
            PagePart::Heading { words } | PagePart::Paragraph { words } => &words[..],
            PagePart::Menu { links, .. } => links,
            _ => &[],
        });
        words.into_iter().find(|it| it.link.as_ref().is_some_and(|link| link.node == node))
    }

    /// The link of a row of a table with this node.
    pub fn row_link(&self, node: u64) -> Option<&PageLink> {
        let rows = self.parts.iter().flat_map(|part| match part {
            PagePart::Table { rows, .. } => &rows[..],
            _ => &[],
        });
        rows.filter_map(|row| row.link.as_ref()).find(|link| link.node == node)
    }

    /// The name of the field, checkbox or choice with this node. The node of a choice can be the
    /// one of any of its options.
    pub fn label(&self, node: u64) -> Option<&str> {
        self.parts.iter().find_map(|part| match part {
            PagePart::Field { node: found, label, .. }
            | PagePart::Check { node: found, label, .. }
                if *found == node =>
            {
                Some(label.as_str())
            }
            PagePart::Choice { label, options, .. }
                if options.iter().any(|option| option.node == node) =>
            {
                Some(label.as_str())
            }
            _ => None,
        })
    }

    /// The options of the choice that has this node among them.
    pub fn options(&self, node: u64) -> Option<&[PageOption]> {
        self.parts.iter().find_map(|part| match part {
            PagePart::Choice { options, .. } => {
                options.iter().any(|option| option.node == node).then_some(&options[..])
            }
            _ => None,
        })
    }

    /// The button with this node, unless it is disabled.
    pub fn button(&self, node: u64) -> Option<PageOption> {
        self.parts.iter().find_map(|part| match part {
            PagePart::Button { node: found, label, disabled: false } if *found == node => {
                Some(PageOption { node, label: label.clone() })
            }
            _ => None,
        })
    }
}

/// One thing on a page. `node` is the number that the browser gave to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "part", rename_all = "snake_case")]
pub enum PagePart {
    Heading {
        words: Vec<Words>,
    },
    Paragraph {
        words: Vec<Words>,
    },
    /// Text in which every space and line counts.
    Code {
        text: String,
    },
    /// The navigation of a site.
    Menu {
        label: String,
        links: Vec<Words>,
    },
    Table {
        headers: Vec<String>,
        rows: Vec<PageRow>,
    },
    Button {
        node: u64,
        label: String,
        #[serde(default)]
        disabled: bool,
    },
    Field {
        node: u64,
        label: String,
        value: String,
        /// More than one line of text.
        #[serde(default)]
        long: bool,
    },
    Check {
        node: u64,
        label: String,
        checked: bool,
    },
    /// One of several options.
    Choice {
        label: String,
        options: Vec<PageOption>,
        selected: Option<usize>,
        /// All options are visible on the page.
        #[serde(default)]
        open: bool,
    },
    /// Something that SalmOS can't show, in words.
    Missing {
        text: String,
    },
    Line,
}

/// A piece of text. With a link, a click on it leads somewhere.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Words {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<PageLink>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageLink {
    pub node: u64,
    /// Empty when it only runs a script. Then it is a button that looks like a link.
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageRow {
    pub cells: Vec<String>,
    /// The first link in the row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<PageLink>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageOption {
    pub node: u64,
    pub label: String,
}

/// A function of the site.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageTool {
    pub name: String,
    pub description: String,
    /// The names of the fields that it takes, each with a description.
    pub fields: Vec<(String, String)>,
}

/// What a person or an agent does with a page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum PageAction {
    /// Goes to an `http` or `https` address.
    Open {
        url: String,
    },
    Back,
    Forward,
    Reload,
    /// Shows another section of the same page.
    Turn {
        section: usize,
    },
    /// Takes a picture of the page. With `wait` it first waits until the page is still, and gives up
    /// when there is something else to do. When another page has come, it returns that one.
    Look {
        #[serde(default)]
        wait: bool,
    },
    /// Goes where a link of the page leads.
    Follow {
        visit: String,
        link: PageLink,
        /// With a click, which also runs what the page wants to do then. Only the OS sets this, for
        /// the person's own hands. For everybody else it only opens the address of the link.
        #[serde(default)]
        click: bool,
    },
    /// Fills in the fields. Then presses the button, or Enter in the field `enter`.
    Fill {
        visit: String,
        /// The website, for the question to the person.
        site: String,
        fields: Vec<Filled>,
        #[serde(default)]
        button: Option<PageOption>,
        #[serde(default)]
        enter: Option<u64>,
    },
    /// Calls a tool of the site.
    UseTool {
        visit: String,
        site: String,
        name: String,
        input: Value,
    },
    /// Adds an empty tab to the window and shows it.
    NewTab,
    /// Shows another tab. The one before goes on.
    SelectTab {
        index: usize,
    },
    CloseTab {
        index: usize,
    },
    /// Opens the address of the page in the browser that the person uses outside of SalmOS. Their logins
    /// are there, so nobody else may do this.
    OpenOutside,
    /// Does what the person did on the picture, in this order, and takes a new one. Only the OS
    /// sends this.
    Touch {
        touches: Vec<Touch>,
    },
    /// The window was closed, so its page can go. Only the OS sends this.
    Close,
}

impl PageAction {
    /// True when it only changes which tabs there are, or which one the window shows.
    pub fn is_about_tabs(&self) -> bool {
        matches!(
            self,
            PageAction::NewTab | PageAction::SelectTab { .. } | PageAction::CloseTab { .. }
        )
    }

    /// True when it only goes where the page itself leads. Everything else sends something that
    /// whoever does it has chosen: a text in an address, a form, a click on `Buy`.
    pub fn only_looks(&self) -> bool {
        match self {
            PageAction::Back
            | PageAction::Forward
            | PageAction::Reload
            | PageAction::Turn { .. }
            | PageAction::Look { .. }
            | PageAction::Follow { .. }
            | PageAction::NewTab
            | PageAction::SelectTab { .. }
            | PageAction::Close => true,
            PageAction::Open { .. }
            | PageAction::Fill { .. }
            | PageAction::UseTool { .. }
            | PageAction::CloseTab { .. }
            | PageAction::OpenOutside
            | PageAction::Touch { .. } => false,
        }
    }
}

/// A field of a form and what goes in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Filled {
    pub node: u64,
    /// The name of the field, for people.
    pub label: String,
    pub value: FieldValue,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldValue {
    Text(String),
    Checked(bool),
    /// The field is an option, and this is its label.
    Chosen(String),
}
