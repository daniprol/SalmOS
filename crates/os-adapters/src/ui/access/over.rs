//! What is on top of the windows: menus, questions, notices, the agent box, the window switcher.

use accesskit::{Node, NodeId, Role};
use os_core::{Date, UiNode, tr, tr_with};

use super::Goal;
use super::names::joined;
use super::writer::{Claim, Writer, named};
use crate::ui::context_menu::Does;
use crate::ui::hit::Hit;
use crate::ui::layout::key_caps::KeyCaps;
use crate::ui::layout::{
    ALLOW, ALWAYS, DENY, Parts, Popup, STEPS, ShortcutList, SwitcherPart, date_words,
};
use crate::ui::view_state::{DESKTOP, WidgetKey};

impl Writer<'_> {
    /// The question that covers everything. The keyboard is on No until the person moves it.
    pub fn question(&mut self) -> Option<NodeId> {
        let layout = self.layout;
        let frame = layout.permission.first()?;
        let asked = self.desktop.questions.iter().find(|it| it.id() == Some(frame.window));
        let mut dialog = named(Role::AlertDialog, tr("Permission needed"), frame.rect);
        if let Some(UiNode::Permission { action, because, detail, .. }) = asked {
            dialog.set_label(joined([Some(tr("Permission needed")), Some(action)]));
            dialog.set_description(joined([Some(&**because), Some(detail)]));
        }
        dialog.set_modal();
        self.text_before = None;
        let mut inside = Vec::new();
        for (at, placed) in layout.permission.iter().enumerate().skip(1) {
            // Its picture says the same as its title.
            if matches!(*placed.node, UiNode::Icon { .. }) {
                continue;
            }
            let Some(id) = self.widget(placed, &[at]) else { continue };
            inside.push(id);
            let answer = placed.id().filter(|id| [DENY, ALLOW, ALWAYS].contains(id));
            if let Some(answer) = answer
                && (answer == DENY || self.view.is_focused(frame.window, answer))
            {
                self.claim(Claim::Question, id);
            }
        }
        dialog.set_children(inside);
        let id = self.id(("question", frame.window));
        Some(self.add(id, dialog))
    }

    /// The open menu, the window switcher and the list of all shortcuts.
    pub fn on_top(&mut self) -> Vec<NodeId> {
        let layout = self.layout;
        let popup = layout.popup.as_ref().map(|popup| self.popup(popup));
        let switcher = layout.switcher.as_ref().map(|part| self.switcher(part));
        let list = layout.shortcut_list.as_ref().map(|list| self.shortcut_list(list));
        popup.into_iter().chain(switcher).chain(list).collect()
    }

    fn popup(&mut self, popup: &Popup) -> NodeId {
        let owner = self.layout.find(&popup.owner.window, &popup.owner.widget);
        let is_select = owner.is_some_and(|it| matches!(&*it.node, UiNode::Select { .. }));
        let (role, item_role) = if popup.is_context || !is_select && popup.calendar.is_none() {
            (Role::Menu, Role::MenuItem)
        } else {
            (Role::ListBox, Role::ListBoxOption)
        };
        let menu_id = self.id(("popup", &popup.owner));
        self.claim(Claim::Popup, menu_id);
        let mut children = Vec::new();
        for line in popup.card.iter().flat_map(|card| &card.lines) {
            let id = self.id(("mark", &line.words));
            children.push(self.add(id, named(Role::Label, &*line.words, line.rect)));
        }
        let count = popup.items.iter().filter(|item| !item.is_divider()).count();
        let mut position = 0;
        for (index, item) in popup.items.iter().enumerate() {
            if item.is_divider() {
                continue;
            }
            let is_button = matches!(item.does, Does::Month(_));
            let words = match &item.does {
                Does::Month(months) => month_button(*months).to_string(),
                Does::Day(day) => {
                    Date::read(day).map_or_else(|| item.label.clone(), |_| date_words(day))
                }
                // Days that the field doesn't take, and months without any that it takes.
                Does::Nothing if popup.calendar.is_some() => continue,
                _ => item.label.clone(),
            };
            let role = if is_button { Role::Button } else { item_role };
            let mut node = named(role, words, item.rect);
            if !item.keys.is_empty() {
                node.set_keyboard_shortcut(&*item.keys);
            }
            if popup.calendar.is_none() {
                node.set_position_in_set(position);
                node.set_size_of_set(count);
                position += 1;
            }
            if !item.can_choose() {
                node.set_disabled();
            }
            let is_highlighted = popup.highlighted == Some(index);
            if role == Role::ListBoxOption {
                node.set_selected(is_highlighted);
            }
            let id = self.id(("choice", &popup.owner, index));
            if is_highlighted {
                self.claim(Claim::Popup, id);
            }
            let hit = Hit::PopupItem { owner: popup.owner.clone(), index };
            children.push(self.add_goal(id, node, Goal::Click(hit)));
        }
        let name = match (&popup.calendar, owner.map(|it| &*it.node)) {
            (Some(calendar), _) => &calendar.month.0,
            (_, Some(UiNode::Menu { label, .. })) => label,
            _ if popup.is_context => tr("What you can do here"),
            _ => "",
        };
        let mut menu = named(role, name, popup.rect);
        menu.set_children(children);
        self.add(menu_id, menu)
    }

    fn switcher(&mut self, part: &SwitcherPart) -> NodeId {
        let mut children = Vec::new();
        for (index, tile) in part.tiles.iter().enumerate() {
            let mut node = named(Role::ListBoxOption, &*tile.title, tile.rect);
            node.set_position_in_set(index);
            node.set_size_of_set(part.tiles.len());
            node.set_selected(index == part.chosen);
            let id = self.id(("tile", index, &tile.title));
            if index == part.chosen {
                self.claim(Claim::OnTop, id);
            }
            children.push(self.add_goal(id, node, Goal::Click(Hit::Tile(index))));
        }
        let mut list = named(Role::ListBox, tr("Switch windows"), part.ground);
        list.set_size_of_set(part.tiles.len());
        list.set_children(children);
        let id = self.id("switcher");
        self.add(id, list)
    }

    fn shortcut_list(&mut self, list: &ShortcutList) -> NodeId {
        let mut children = Vec::new();
        for row in &list.rows {
            let words = format!("{}: {}", row.name, keys_of(&row.keys));
            let id = self.id(("shortcut", &row.name));
            children.push(self.add(id, named(Role::Label, words, row.rect)));
        }
        let mut node = named(Role::Dialog, tr("Keyboard shortcuts"), list.ground);
        node.set_children(children);
        let id = self.id("shortcut list");
        self.claim(Claim::OnTop, id);
        self.add(id, node)
    }

    /// What apps say in the corner. Each notice is a button that leads to its app.
    pub fn notices(&mut self) -> Vec<NodeId> {
        let layout = self.layout;
        let mut ids = Vec::new();
        for placed in &layout.notices {
            let is_ground = matches!(placed.parts, Parts::Notice(_));
            let id = self.id(("notice", placed.window, is_ground));
            let notice = self.desktop.notices.iter().find(|it| it.window == placed.window);
            let Some(notice) = notice else { continue };
            let title = &*notice.title;
            let (words, goal) = if is_ground {
                let words = joined([Some(&*notice.app), Some(title), Some(&notice.text)]);
                (words, Goal::Window(placed.window.into()))
            } else {
                let words = tr_with("Dismiss “{title}”", &[("title", &title)]);
                (words, Goal::Dismiss(placed.window.into()))
            };
            ids.push(self.add_goal(id, named(Role::Button, words, placed.rect), goal));
        }
        ids
    }

    pub fn agent_box(&mut self) -> Option<NodeId> {
        let layout = self.layout;
        let ground = layout.agent_box.first()?;
        self.text_before = None;
        let mut inside = Vec::new();
        for (at, placed) in layout.agent_box.iter().enumerate().skip(1) {
            inside.extend(self.widget(placed, &[at]));
        }
        let mut node = Node::new(Role::Dialog);
        node.set_label(tr("Talk with the agent"));
        node.set_bounds(super::bounds(ground.rect));
        node.set_children(inside);
        let id = self.id("agent box");
        // Its input has the keyboard also when the person clicked beside a widget of it.
        if self.view.focus.as_ref().is_some_and(|it: &WidgetKey| it.window == DESKTOP) {
            self.claim(Claim::Usual, id);
        }
        Some(self.add(id, node))
    }
}

fn month_button(months: i64) -> &'static str {
    let [year_back, back, on, _] = STEPS;
    match months {
        _ if months == year_back => tr("Previous year"),
        _ if months == back => tr("Previous month"),
        _ if months == on => tr("Next month"),
        _ => tr("Next year"),
    }
}

/// Such as `Ctrl K, F6`.
fn keys_of(keys: &KeyCaps) -> String {
    let shown: Vec<String> = keys.shown.iter().map(|(_, caps)| caps.join(" ")).collect();
    shown.join(", ")
}
