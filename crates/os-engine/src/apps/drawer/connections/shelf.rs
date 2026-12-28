//! The shelf itself: the connections that the person has, the well-known ones, and what the public list has.

use os_core::{
    ButtonKind, FoundServer, IconName, ServiceInfo, TextStyle, UiNode, tr, tr_with, translation,
};

use super::stage::{icon, in_short, in_words, is_mine, name, needs_person};
use super::{FOUND, OPEN};
use crate::apps::drawer::Drawer;
use crate::apps::drawer::mine::titled;
use crate::apps::widgets::{column, count, dim, icon_list, row, scroll, shorten, spaced, text};
use crate::question::visible;
use crate::services::well_known::{WELL_KNOWN, WellKnown};

/// How many well-known ones are there at first, and beside the person's own.
const MANY: usize = 9;
const FEW: usize = 6;
/// How much of the words of a stranger is on a card.
const MAX_ABOUT: usize = 160;

/// A service that the person could connect.
struct Offer {
    id: String,
    name: String,
    about: String,
    icon: IconName,
}

impl Drawer {
    /// The person's connections with the words that they are looking for.
    pub fn mine(&self) -> Vec<&ServiceInfo> {
        let words = self.sought();
        let services = self.system.services.iter().filter(|info| is_mine(info));
        services.filter(|info| info.service.name.to_lowercase().contains(&words)).collect()
    }

    pub fn some_need_person(&self) -> bool {
        let mut mine = self.system.services.iter().filter(|info| is_mine(info));
        mine.any(|info| needs_person(info, &self.system))
    }

    /// How many connections have these words, of those that are there and those that could be.
    pub fn count_connections(&self) -> usize {
        self.mine().len() + self.offers().len()
    }

    fn sought(&self) -> String {
        self.model.words.trim().to_lowercase()
    }

    fn offers(&self) -> Vec<Offer> {
        let words = self.sought();
        let known = self.system.services.iter().filter(|info| !is_mine(info)).map(|info| Offer {
            id: info.service.id.clone(),
            name: name(info),
            about: in_short(info).into(),
            icon: icon(info),
        });
        let is_there = |server: &&WellKnown| {
            let places = self.system.services.iter().filter_map(|info| info.service.added());
            places.into_iter().any(|added| added.place == server.place)
        };
        let others = WELL_KNOWN.iter().filter(|it| !is_there(it)).map(|server| Offer {
            id: server.id(),
            name: server.name.into(),
            about: translation(server.about).unwrap_or(server.about).into(),
            icon: server.icon,
        });
        let has = |text: &str| text.to_lowercase().contains(&words);
        known.chain(others).filter(|it| has(&it.name) || has(&it.about)).collect()
    }

    pub fn all_connections(&self) -> UiNode {
        let words = self.model.words.trim();
        let is_search = !words.is_empty();
        let looked = is_search && self.system.adding.words == words;
        let mine = self.mine();
        let has_none = !self.system.services.iter().any(is_mine);
        let heading = if is_search {
            tr_with("Connections: {words}", &[("words", &words)])
        } else {
            tr("Connections").into()
        };
        let warning = tr(
            "From the public list of MCP servers. Everybody can publish there, and nobody has checked these.",
        );
        let mut offers = self.offers();
        let has_own = !mine.is_empty() || !offers.is_empty();
        let about = if looked && !has_own {
            warning
        } else if looked {
            tr("Services and programs that your agent and your apps can use")
        } else if is_search {
            tr("Press Enter to look in the public list of MCP servers too")
        } else if has_none {
            tr(
                "With one, your agent and your apps can use a service such as Notion, or a program on this computer",
            )
        } else {
            tr("Services and programs that your agent and your apps can use")
        };
        let names = spaced(2, vec![text(heading, TextStyle::Heading), dim(about)]);
        let mut parts = vec![row(vec![names, add_button()])];
        if !mine.is_empty() {
            parts.push(self.list_of(&mine));
        }
        offers.truncate(if has_none || is_search { MANY } else { FEW });
        if !offers.is_empty() {
            let cards = offers.into_iter().map(card).collect();
            let grid = UiNode::Grid { cols: 3, least: Some(200), gap: None, children: cards };
            let title = if is_search { tr("Well-known") } else { tr("Add one of these") };
            parts.push(titled(title, vec![grid]));
        }
        if looked && has_own {
            parts.push(titled(tr("In the public list"), vec![dim(warning), self.found()]));
        } else if looked {
            parts.push(self.found());
        } else if !is_search {
            parts.push(UiNode::Flow {
                children: vec![
                    dim(tr("Not here? Write its name above and press Enter to look in the public list of MCP servers, or").to_string() + " "),
                    link("add_own", tr("paste what its website gives you").into(), TextStyle::Normal),
                    dim("."),
                ],
            });
        }
        scroll("connections", parts)
    }

    fn list_of(&self, mine: &[&ServiceInfo]) -> UiNode {
        let rows = mine.iter().map(|info| (icon(info), name(info)));
        let (words, colors) = mine.iter().map(|info| in_words(info, &self.system)).unzip();
        let mut list = icon_list("mine", rows, None);
        if let UiNode::List { notes, tones, .. } = &mut list {
            (*notes, *tones) = (words, colors);
        }
        column(vec![list])
    }

    fn found(&self) -> UiNode {
        let adding = &self.system.adding;
        if !adding.find_problem.is_empty() {
            return dim(tr_with(
                "The public list can't be reached now: {problem}",
                &[("problem", &adding.find_problem)],
            ));
        }
        let Some(found) = &adding.found else { return dim(tr("Looking…")) };
        if found.is_empty() {
            return dim(tr("Nothing has these words"));
        }
        let children = found.iter().enumerate().map(|(index, server)| found_card(index, server));
        UiNode::Grid { cols: 2, least: Some(300), gap: None, children: children.collect() }
    }

    pub fn connections_status(&self) -> String {
        let words = self.model.words.trim();
        if !words.is_empty() && self.system.adding.words == words {
            let found = self.system.adding.found.as_ref().map(Vec::len);
            return found.map_or(String::new(), |found| {
                tr_with("{count} found in the public list", &[("count", &found)])
            });
        }
        if !words.is_empty() {
            return tr("Enter looks in the public list").into();
        }
        let mine: Vec<_> = self.system.services.iter().filter(|info| is_mine(info)).collect();
        if mine.is_empty() {
            return tr("No connections yet").into();
        }
        let all = count(mine.len(), tr("1 connection"), tr("{count} connections"));
        let needy = mine.iter().filter(|info| needs_person(info, &self.system)).count();
        if needy == 0 {
            return all;
        }
        format!("{all}, {}", count(needy, tr("1 needs you"), tr("{count} need you")))
    }
}

fn add_button() -> UiNode {
    let mut add = UiNode::button("add_own", tr("Add your own"), ButtonKind::Normal);
    if let UiNode::Button { icon, .. } = &mut add {
        *icon = Some(IconName::Plus);
    }
    add
}

pub fn link(id: &str, label: String, style: TextStyle) -> UiNode {
    UiNode::Link { id: id.into(), label, style }
}

fn picture(id: &str, name: IconName) -> UiNode {
    UiNode::Icon { id: format!("icon:{id}"), name, label: String::new() }
}

fn card(offer: Offer) -> UiNode {
    let name = link(&format!("{OPEN}:{}", offer.id), offer.name, TextStyle::Strong);
    let words = spaced(2, vec![name, dim(offer.about)]);
    let children = vec![row(vec![picture(&offer.id, offer.icon), words])];
    UiNode::Group { label: String::new(), children }
}

fn found_card(index: usize, server: &FoundServer) -> UiNode {
    let line = |words: &str, max| shorten(&visible(words).replace('\n', " "), max);
    let name = link(&format!("{FOUND}:{index}"), line(&server.name, 60), TextStyle::Strong);
    let by = tr_with("by {name}", &[("name", &line(&server.publisher, 60))]);
    let (icon, place) = if server.is_program {
        (IconName::Terminal, tr("a program on this computer"))
    } else {
        (IconName::Globe, tr("on the internet"))
    };
    let children = vec![
        row(vec![picture(&index.to_string(), icon), spaced(2, vec![name, dim(by)])]),
        text(line(&server.about, MAX_ABOUT), TextStyle::Normal),
        dim(place),
    ];
    UiNode::Group { label: String::new(), children }
}
