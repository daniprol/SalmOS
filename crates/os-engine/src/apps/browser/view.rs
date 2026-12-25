//! The window of the browser: a line for the address, and below it the page as widgets.
//!
//! The words of the page are only ever the text of a widget. Every id is made of a word of ours
//! and a number.

use os_core::page::{FieldValue, PageRow, PageTool, Words};
use os_core::{IconName, Page, PagePart, TextStyle, UiNode};

use super::Model;
use super::address::site_of;
use crate::apps::widgets::{
    button, column, dim, input, page as page_window, row, scroll, shorten, text,
};

const WELCOME: &str = "Write an address above, or words to search for, and press Enter.

SalmOS reads the page and shows it with its own widgets, in your theme. The agent reads the same \
widgets, so you can ask it about the page. The last button of the toolbar shows what the page really \
looks like.";

/// A line of links is only short with less text than this.
const SHORT: usize = 40;
const LINES: u16 = 4;

impl Model {
    pub fn view(&self) -> UiNode {
        let page = self.page.as_ref();
        let title = page.map(|page| page.title.trim()).filter(|title| !title.is_empty());
        let title = match title {
            Some(title) => shorten(title, 60),
            None => "Browser".into(),
        };
        let mut children = vec![self.toolbar(page)];
        children.push(match page {
            None if self.loading => dim("Loading…"),
            None => scroll("page", vec![text("The web", TextStyle::Heading), dim(WELCOME)]),
            Some(page) if self.raw => scroll(&place(page, "raw"), self.raw_view()),
            Some(page) => scroll(&place(page, "page"), self.page_view(page)),
        });
        if !self.raw && !self.drafts.is_empty() {
            children.push(row(vec![
                dim("The website gets this when you press a button of the page."),
                button("apply", "Fill in", !self.loading),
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
            if self.raw { "Show it with widgets" } else { "Show what it really looks like" },
            page.is_some(),
        );
        if let UiNode::Button { active, .. } = &mut look {
            *active = self.raw;
        }
        let reload = if self.loading {
            UiNode::icon_button("reload", IconName::Clock, "Loading", false)
        } else {
            UiNode::icon_button("reload", IconName::Reload, "Reload", page.is_some())
        };
        UiNode::Row {
            gap: None,
            children: vec![
                UiNode::icon_button("back", IconName::Back, "Back", can_go_back),
                UiNode::icon_button("forward", IconName::Forward, "Forward", can_go_forward),
                reload,
                input("address", &self.address, "Address or search"),
                look,
            ],
        }
    }

    fn raw_view(&self) -> Vec<UiNode> {
        match self.picture.clone() {
            Some(picture) => {
                vec![UiNode::BitmapBox { w: picture.w, h: picture.h, pixels: picture.pixels }]
            }
            None => vec![dim("Taking a picture…")],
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
            widgets.push(dim("There is nothing to read on this page. Try the raw view."));
        }
        widgets.extend(self.tools(page));
        if page.sections > 1 {
            let (number, last) = (page.section + 1, page.sections);
            widgets.push(UiNode::Separator);
            widgets.push(row(vec![
                button(&format!("section:{}", number - 1), "Previous", number > 1),
                button(&format!("section:{}", number + 1), "Next", number < last),
                dim(format!("Part {number} of {last}")),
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
                id: format!("row:{index}"),
                headers: headers.clone(),
                rows: rows.iter().map(|PageRow { cells, .. }| cells.clone()).collect(),
                selected_index: None,
                icons: Vec::new(),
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
                };
                labeled(label, field)
            }
            PagePart::Check { node, label, checked } => {
                let draft = self.drafts.get(node).map(|draft| &draft.value);
                UiNode::Checkbox {
                    id: format!("check:{node}"),
                    label: label.clone(),
                    checked: match draft {
                        Some(FieldValue::Checked(draft)) => *draft,
                        _ => *checked,
                    },
                    done_style: false,
                }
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
        let label = format!("Functions of {}", site_of(&page.url));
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
            length < SHORT && words.iter().all(|it| it.link.is_some() || it.text.trim().is_empty())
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
        if !spaced.is_empty() {
            spaced.push(text(" ", TextStyle::Normal));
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
