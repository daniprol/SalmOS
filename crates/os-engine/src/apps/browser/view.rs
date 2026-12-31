//! The window of the browser: a line for the address, and below it the page as widgets.
//!
//! The words of the page are only ever the text of a widget. Every id is made of a word of ours
//! and a number.

use os_core::page::{FieldValue, PageRow, PageTool, Words};
use os_core::{ButtonKind, IconName, Page, PagePart, TextStyle, UiNode, to_translate, tr, tr_with};

use super::address::site_of;
use super::{Model, Trouble};
use crate::apps::widgets::{
    button, checkbox, column, dim, input, page as page_window, page_picture, row, scroll, shorten,
    text,
};

pub const WELCOME: &str = to_translate("Write an address above, or words to search for, and press Enter.

You can ask the agent about the page that is open. It reads the text of the page, but not what you type \
there. The last button of the toolbar shows the page with the widgets of SalmOS, in your theme.");

const NO_BROWSER: &str = to_translate(
    "SalmOS has no engine of its own for web pages. It uses the one of Chromium, \
Chrome, Brave or Edge, without showing their windows. None of them is on this computer.",
);
const BROKEN_BROWSER: &str = to_translate(
    "SalmOS uses Chromium, Chrome, Brave or Edge to load web pages, without \
showing their windows. There is one on this computer, but it did not start.",
);
const INSTALL: &str = to_translate(
    "The button writes this command into a terminal. Press Enter there to start it, \
and come back when it has finished.",
);
const INSTALL_YOURSELF: &str =
    to_translate("Install one of them the way you install other programs, and come back.");

/// A line of links is only short with less text than this.
const SHORT: usize = 40;
const LINES: u16 = 4;

impl Model {
    pub fn view(&self, has_names: bool) -> UiNode {
        let content = match (&self.page, &self.trouble) {
            (_, Some(trouble)) => scroll("trouble", self.trouble_view(trouble)),
            (None, _) if self.loading => scroll("page", Vec::new()),
            (None, _) => scroll("page", self.start_view()),
            (Some(_), _) if !self.as_widgets => page_picture("picture", self.look.picture.clone()),
            (Some(page), _) => scroll(&place(page, "page"), self.page_view(page)),
        };
        self.window(Some(content), has_names)
    }

    /// The window around what it shows.
    pub fn window(&self, content: Option<UiNode>, has_names: bool) -> UiNode {
        let page = self.page.as_ref();
        let title = page.map(|page| page.title.trim()).filter(|title| !title.is_empty());
        let title = match title {
            Some(title) => shorten(title, 60),
            None => tr("Browser").into(),
        };
        let mut children = vec![self.toolbar(page)];
        children.extend(self.tabs_view(has_names));
        children.extend(content);
        // Not below a picture, because the page would have to arrange itself again for the smaller space.
        if self.loading && self.as_widgets {
            children.push(dim(tr("Loading…")));
        } else if !self.as_widgets && !self.look.said.is_empty() {
            children.push(dim(tr_with("The page says: {text}", &[("text", &self.look.said)])));
        }
        if self.as_widgets && !self.drafts.is_empty() {
            children.push(row(vec![
                dim(tr("The website gets this when you press a button of the page.")),
                button("apply", tr("Fill in"), !self.loading),
            ]));
        }
        page_window(&title, 760, 500, children)
    }

    /// Enter in the address opens it, so there is no button for that.
    fn toolbar(&self, page: Option<&Page>) -> UiNode {
        let (can_go_back, can_go_forward) =
            page.map_or((false, false), |page| (page.can_go_back, page.can_go_forward));
        let mut look = UiNode::icon_button(
            "view",
            IconName::Picture,
            if self.as_widgets {
                tr("Show what it really looks like")
            } else {
                tr("Show it with widgets")
            },
            page.is_some(),
        );
        if let UiNode::Button { active, .. } = &mut look {
            *active = self.as_widgets;
        }
        let reload = if self.loading {
            UiNode::icon_button("reload", IconName::Clock, tr("Loading"), false)
        } else {
            UiNode::icon_button("reload", IconName::Reload, tr("Reload"), page.is_some())
        };
        let is_kept = page.is_some_and(|page| self.bookmarks.contains(&page.url));
        let hint = if is_kept { tr("Remove the bookmark") } else { tr("Keep as a bookmark") };
        let mut star = UiNode::icon_button("star", IconName::Star, hint, page.is_some());
        if let UiNode::Button { active, .. } = &mut star {
            *active = is_kept;
        }
        let mut address = input("address", &self.address, tr("Address or search"));
        if let UiNode::Input { select_all, .. } = &mut address {
            *select_all = true;
        }
        UiNode::Row {
            gives: Default::default(),
            gap: None,
            children: vec![
                UiNode::icon_button("back", IconName::Back, tr("Back"), can_go_back),
                UiNode::icon_button("forward", IconName::Forward, tr("Forward"), can_go_forward),
                reload,
                address,
                star,
                UiNode::icon_button("new_tab", IconName::Plus, tr("New tab"), page.is_some()),
                UiNode::icon_button(
                    "outside",
                    IconName::Export,
                    tr("Open in your own browser"),
                    page.is_some(),
                ),
                look,
            ],
        }
    }

    /// What went wrong, in the middle of the window, and how to go on.
    fn trouble_view(&self, trouble: &Trouble) -> Vec<UiNode> {
        let again = |kind| UiNode::button("go", tr("Try again"), kind);
        match trouble {
            Trouble::NotOpened { reason } => vec![
                text(tr("This page did not open"), TextStyle::Heading),
                text(reason, TextStyle::Normal),
                row(vec![again(ButtonKind::Primary)]),
            ],
            Trouble::NoBrowser { problem, install } => {
                let mut nodes =
                    vec![text(tr("The browser needs Chromium or Chrome"), TextStyle::Heading)];
                if problem.is_empty() {
                    nodes.push(text(tr(NO_BROWSER), TextStyle::Normal));
                } else {
                    nodes.push(text(tr(BROKEN_BROWSER), TextStyle::Normal));
                    nodes.push(dim(problem));
                }
                if install.is_empty() {
                    nodes.push(text(tr(INSTALL_YOURSELF), TextStyle::Normal));
                    nodes.push(row(vec![again(ButtonKind::Primary)]));
                } else {
                    nodes.push(text(tr(INSTALL), TextStyle::Normal));
                    nodes.push(text(install, TextStyle::Mono));
                    nodes.push(row(vec![
                        UiNode::button("install", tr("Install it"), ButtonKind::Primary),
                        again(ButtonKind::Normal),
                    ]));
                }
                nodes
            }
        }
    }

    fn page_view(&self, page: &Page) -> Vec<UiNode> {
        let mut widgets = Vec::new();
        let parts: Vec<(usize, &PagePart)> = page.parts.iter().enumerate().collect();
        // Buttons that follow each other, and links in lines of their own, share their lines.
        for run in parts.chunk_by(|a, b| is_small(a.1) && is_small(b.1)) {
            let mut nodes: Vec<UiNode> =
                run.iter().filter_map(|(index, part)| self.part(*index, part)).collect();
            if nodes.len() > 1 {
                nodes = vec![UiNode::Flow { children: spaced(nodes) }];
            }
            widgets.append(&mut nodes);
        }
        if widgets.is_empty() {
            widgets.push(dim(tr("There is nothing to read on this page. Its picture may show more: press the last button of the toolbar.")));
        }
        widgets.extend(self.tools(page));
        if page.sections > 1 {
            let (number, last) = (page.section + 1, page.sections);
            widgets.push(UiNode::Separator);
            widgets.push(row(vec![
                button(&format!("section:{}", number - 1), tr("Previous part"), number > 1),
                button(&format!("section:{}", number + 1), tr("Next part"), number < last),
                dim(tr_with("Part {number} of {last}", &[("number", &number), ("last", &last)])),
            ]));
        }
        widgets
    }

    fn part(&self, index: usize, part: &PagePart) -> Option<UiNode> {
        Some(match part {
            PagePart::Heading { words } => flow(words, TextStyle::Heading),
            PagePart::Paragraph { words } => flow(words, TextStyle::Normal),
            PagePart::Code { text: code } => text(code, TextStyle::Mono),
            PagePart::Missing { text } => dim(text),
            PagePart::Line => UiNode::Separator,
            // In a row of its own it looks like a menu bar.
            PagePart::Menu { label, links } => row(vec![UiNode::Menu {
                id: format!("menu:{index}"),
                label: label.clone(),
                items: links.iter().map(|link| shorten(&link.text, SHORT)).collect(),
                icons: Vec::new(),
            }]),
            PagePart::Table { headers, rows } => UiNode::Table {
                selected: None,
                drops: Vec::new(),
                gives: Vec::new(),
                id: format!("row:{index}"),
                headers: headers.clone(),
                rows: rows.iter().map(|PageRow { cells, .. }| cells.clone()).collect(),
                selected_index: None,
                icons: Vec::new(),
                tones: Vec::new(),
                tone_column: None,
            },
            PagePart::Button { node, label, disabled } => {
                button(&format!("press:{node}"), &shorten(label, SHORT), !disabled)
            }
            PagePart::Field { node, label, value, long } => {
                let value = match self.drafts.get(node).map(|draft| &draft.value) {
                    Some(FieldValue::Text(draft)) => draft,
                    _ => value,
                };
                let field = UiNode::Input {
                    id: format!("field:{node}"),
                    value: value.clone(),
                    placeholder: label.clone(),
                    rows: if *long { LINES } else { 1 },
                    plain: false,
                    style: TextStyle::Normal,
                    secret: false,
                    select_all: false,
                    keys: false,
                    own: false,
                };
                labeled(label, field)
            }
            PagePart::Check { node, label, checked } => {
                let draft = self.drafts.get(node).map(|draft| &draft.value);
                let checked = match draft {
                    Some(FieldValue::Checked(draft)) => *draft,
                    _ => *checked,
                };
                checkbox(&format!("check:{node}"), label, checked)
            }
            PagePart::Choice { label, options, selected, open } => {
                let id = format!("choice:{}", options.first()?.node);
                let draft = options.iter().position(|it| self.drafts.contains_key(&it.node));
                // No option has this position, so none looks chosen.
                let selected_index = draft.or(*selected).unwrap_or(options.len());
                let options = options.iter().map(|option| option.label.clone()).collect();
                let choice = if *open {
                    UiNode::Radio { id, options, selected_index }
                } else {
                    UiNode::Select { id, options, selected_index }
                };
                labeled(label, choice)
            }
        })
    }

    /// What the site offers to agents. A person can use it too.
    fn tools(&self, page: &Page) -> Option<UiNode> {
        let tool = |(position, tool): (usize, &PageTool)| {
            let field = |(index, (name, about)): (usize, &(String, String))| {
                let id = format!("{position}.{index}");
                let value = self.inputs.get(&id).map_or("", String::as_str);
                input(&format!("input:{id}"), value, if about.is_empty() { name } else { about })
            };
            let mut nodes = vec![dim(&tool.description)];
            nodes.extend(tool.fields.iter().enumerate().map(field));
            nodes.push(button(&format!("tool:{position}"), &shorten(&tool.name, SHORT), true));
            column(nodes)
        };
        let children: Vec<UiNode> = page.tools.iter().enumerate().map(tool).collect();
        let label = tr_with("Functions of {site}", &[("site", &site_of(&page.url))]);
        (!children.is_empty()).then_some(UiNode::Group { label, children })
    }
}

/// The scroll position belongs to one section of one page.
fn place(page: &Page, name: &str) -> String {
    format!("{name}:{}:{}", page.visit, page.section)
}

fn is_small(part: &PagePart) -> bool {
    match part {
        PagePart::Button { .. } => true,
        PagePart::Paragraph { words } => {
            let length: usize = words.iter().map(|it| it.text.len()).sum();
            length < SHORT
                && words.iter().all(|it| it.link.is_some() || ["", "·"].contains(&it.text.trim()))
        }
        _ => false,
    }
}

fn flow(words: &[Words], style: TextStyle) -> UiNode {
    let node = |words: &Words| match &words.link {
        Some(link) => {
            UiNode::Link { id: format!("link:{}", link.node), label: words.text.clone(), style }
        }
        None => text(&words.text, style),
    };
    match words {
        // Plain text needs no flow.
        [Words { text: content, link: None }] => text(content, style),
        _ => UiNode::Flow { children: words.iter().map(node).collect() },
    }
}

fn spaced(nodes: Vec<UiNode>) -> Vec<UiNode> {
    let mut spaced = Vec::new();
    for node in nodes {
        let is_link = matches!(spaced.last(), Some(UiNode::Link { .. }));
        if !spaced.is_empty() {
            let is_next = is_link && matches!(node, UiNode::Flow { .. });
            spaced.push(text(if is_next { " · " } else { " " }, TextStyle::Normal));
        }
        match node {
            UiNode::Flow { children } => spaced.extend(children),
            node => spaced.push(node),
        }
    }
    spaced
}

fn labeled(label: &str, node: UiNode) -> UiNode {
    if label.is_empty() { node } else { column(vec![dim(label), node]) }
}
