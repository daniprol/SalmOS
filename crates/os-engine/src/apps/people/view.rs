//! How People looks: the list of pages at the left, and the open page.

use os_core::online::plain;
use os_core::{Card, IconName, UiNode, tr};

use super::{People, Place, Row, person};
use crate::apps::widgets::{button, dim, input, page, row, scroll, split};

impl People {
    /// The pages with their rows in the list. The words in the field leave out people who don't fit.
    pub(super) fn places(&self) -> Vec<(Place, Row)> {
        let circle = &self.system.circle;
        let words = plain(self.model.find.trim().trim_start_matches('@'));
        let is_in = |name: &str| plain(name).contains(&words);
        let fits = |card: &Card| {
            let login = circle.accounts.get(&card.key);
            is_in(&card.name) || is_in(&card.handle) || login.is_some_and(|login| is_in(login))
        };
        let mut places = vec![(Place::You, Row::new(IconName::Computer, tr("You")))];
        let waiting = circle.waiting.iter().filter(|it| fits(it));
        places.extend(waiting.map(|card| {
            let row = Row::new(IconName::Question, &card.name).noted(tr("new"));
            (Place::Waiting(card.key.clone()), row)
        }));
        let contacts = circle.contacts.iter();
        places.extend(contacts.filter(|it| fits(&it.card)).map(|it| {
            let note = match circle.new_from(&it.card.key) {
                0 => String::new(),
                new => new.to_string(),
            };
            let row = Row::new(IconName::Person, &it.card.name).noted(note);
            (Place::Person(it.card.key.clone()), row)
        }));
        let groups = circle.groups.iter().filter(|it| is_in(&it.name) || is_in(&it.handle));
        places.extend(groups.map(|group| {
            (Place::Group(group.handle.clone()), Row::new(IconName::Users, &group.name))
        }));
        let spaces = self.model.spaces.rows(&self.system).into_iter().enumerate();
        places.extend(spaces.map(|(index, row)| (Place::Space(index), row)));
        places
    }

    pub(super) fn default_view(&self, for_agent: bool) -> UiNode {
        let (model, system) = (&self.model, &self.system);
        let content = match &model.at {
            Place::You if model.devices.is_alone() => model.devices.view(system),
            Place::You => [model.me.view(system), model.devices.view(system)].concat(),
            Place::Space(index) => model.spaces.view(*index, system),
            _ if for_agent => vec![dim("Only the person sees this page.")],
            Place::Found => person::found(system),
            Place::Waiting(key) => person::waiting(key, system),
            Place::Person(key) => model.person.view(key, system, &model.folders, &model.times),
            Place::NewGroup => model.group.view_new(system),
            Place::Group(handle) => model.group.view(handle, system, &model.folders, &model.times),
        };
        let places = self.places();
        let selected_index = places.iter().position(|(place, _)| *place == model.at);
        let id = format!("page:{}", selected_index.unwrap_or_default());
        let mut list = UiNode::List {
            depths: Vec::new(),
            selected: None,
            drops: Vec::new(),
            gives: Vec::new(),
            id: "who".into(),
            items: Vec::new(),
            icons: Vec::new(),
            notes: Vec::new(),
            selected_index,
            tones: Vec::new(),
        };
        if let UiNode::List { items, icons, notes, .. } = &mut list {
            for (_, row) in places {
                items.push(row.name);
                icons.push(row.icon);
                notes.push(row.note);
            }
        }
        let tools = row(vec![
            UiNode::icon_button("group_new", IconName::Plus, tr("New group"), true),
            input("find", &model.find, tr("Find people by name, @name or GitHub account")),
            button("device_join", tr("Join…"), true),
        ]);
        let about = dim(tr("People you know, your devices, and what you share"));
        page(tr("People"), 900, 640, vec![tools, split(0.24, list, scroll(&id, content)), about])
    }
}
