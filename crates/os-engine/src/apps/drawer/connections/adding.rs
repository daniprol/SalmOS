//! The page for what the person pastes, and the pages of servers that they could add.

use os_core::{ButtonKind, FoundServer, IconName, TextStyle, UiNode, tr, tr_with, translation};

use super::page::{Known, program, what_happens};
use super::stage::{MAX_PLACE, host, whereabouts};
use super::values::secret;
use crate::apps::drawer::Drawer;
use crate::apps::drawer::mine::{head, titled};
use crate::apps::widgets::{dim, row, scroll, shorten, spaced, table, text};
use crate::question::visible;
use crate::services::well_known::WellKnown;

impl Drawer {
    pub fn adding_page(&self) -> UiNode {
        let about =
            tr("Its website usually has a page about MCP. Copy what is there, and paste it here");
        let names = vec![text(tr("Add your own"), TextStyle::Heading), dim(about)];
        let mut field = vec![
            text(tr("Address, command or JSON"), TextStyle::Strong),
            secret("server.new", tr("Paste it here and press Enter")),
        ];
        let problem = &self.model.connections.problem;
        field.push(if problem.is_empty() {
            dim(tr("It shows stars, because there is often a key in it. Then you see what SalmOS understood."))
        } else {
            text(visible(problem), TextStyle::Error)
        });
        let examples = [
            (IconName::Globe, tr("An address"), "https://mcp.example.com/mcp"),
            (IconName::Terminal, tr("A command"), "npx -y @example/mcp-server"),
            (IconName::File, tr("JSON for another program"), "{ \"mcpServers\": { … } }"),
        ];
        let rows =
            examples.iter().map(|(_, kind, example)| vec![kind.to_string(), example.to_string()]);
        let icons = examples.iter().map(|(icon, ..)| *icon).collect();
        let examples =
            table("examples", &[tr("Kind"), tr("For example")], rows.collect(), icons, None);
        let command = text("salmos mcp add https://mcp.example.com/mcp", TextStyle::Mono);
        scroll(
            "add",
            vec![
                row(vec![back(), spaced(2, names)]),
                spaced(6, field),
                titled(tr("What you can paste"), vec![examples]),
                UiNode::Flow {
                    children: vec![dim(tr("In the terminal:").to_string() + " "), command],
                },
            ],
        )
    }
}

pub fn back() -> UiNode {
    UiNode::icon_button("back", IconName::Back, tr("Back"), true)
}

pub fn well_known_page(server: &WellKnown) -> UiNode {
    let about = translation(server.about).unwrap_or(server.about);
    let known = Known { icon: server.icon, name: server.name, about, by: None };
    not_added(&known, server.place, server.is_program())
}

pub fn found_page(server: &FoundServer) -> UiNode {
    let line = |words: &str, max| shorten(&visible(words).replace('\n', " "), max);
    let icon = if server.is_program { IconName::Terminal } else { IconName::Globe };
    let (name, about) = (line(&server.name, 60), line(&server.about, 300));
    let by = tr_with("by {name}", &[("name", &line(&server.publisher, 60))]);
    let known = Known { icon, name: &name, about: &about, by: Some(&by) };
    not_added(&known, &server.place, server.is_program)
}

/// A server that the person looks at before they add it.
fn not_added(known: &Known, place: &str, is_program: bool) -> UiNode {
    let button = if is_program {
        UiNode::button("connect", tr("Add it"), ButtonKind::Normal)
    } else {
        UiNode::button("connect", tr("Connect"), ButtonKind::Primary)
    };
    let mut parts = vec![known.head(&whereabouts(place, is_program), vec![button])];
    if is_program {
        parts.push(program(place, true));
        parts.push(dim(tr("It doesn't start yet. First you see what it needs.")));
    } else {
        parts.push(what_happens(known.name, &host(place), false));
    }
    if known.by.is_some() {
        parts.push(dim(tr("From the public list of MCP servers. Everybody can publish there, and nobody has checked these.")));
    }
    scroll("one", parts)
}

impl Known<'_> {
    pub fn head(&self, place: &str, buttons: Vec<UiNode>) -> UiNode {
        let place = match self.by {
            Some(by) => format!("{place} · {by}"),
            None => place.to_string(),
        };
        let mut lines = vec![dim(shorten(&place, 2 * MAX_PLACE))];
        if !self.about.is_empty() {
            lines.insert(0, text(self.about, TextStyle::Normal));
        }
        row([vec![back(), head(self.icon, self.name, lines)], buttons].concat())
    }
}
