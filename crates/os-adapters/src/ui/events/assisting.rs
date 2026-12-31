//! What a person does with a screen reader, a voice or a switch. It leads to the same functions as the mouse and
//! the keys, so nobody gets around a question this way.

use os_core::{Message, Selection, Spot, UiNode};
use serde_json::json;

use super::mouse::bring_to_front;
use super::{Controller, Key, Mods, Scene, find, os_message};
use crate::ui::context_menu::Does;
use crate::ui::hit::Hit;
use crate::ui::layout::{ALLOW, ALWAYS, DENY, DISMISS, Parts};
use crate::ui::view_state::{BOX_INPUT, Caret, DESKTOP, WidgetKey};

/// What something on the screen stands for when the person does something with it.
#[derive(Debug, Clone, PartialEq)]
pub enum Goal {
    /// The same as a click there.
    Click(Hit),
    /// A window, which comes to the front.
    Window(String),
    /// Sends away what the app of this window said.
    Dismiss(String),
    /// Some letters of a text, by their numbers, and the place after the last one. In an input all of them are
    /// in the line 0.
    Letters { key: WidgetKey, line: usize, letters: Vec<usize> },
}

/// What the person does with it.
#[derive(Debug, Clone, PartialEq)]
pub enum Assist {
    /// Its usual use, such as pressing a button or choosing a row.
    Press(Goal),
    /// Only the keyboard goes there.
    Focus(Goal),
    /// One step more, or less.
    Step { goal: Goal, up: bool },
    /// Another number, for a slider.
    Slide { goal: Goal, value: f64 },
    /// Selects from one letter to another. The caret is at `to`.
    Select { key: WidgetKey, from: Spot, to: Spot },
    /// Writes in the place of what is selected there, or of everything.
    Write { goal: Goal, text: String, replaces_all: bool },
}

impl Assist {
    fn hit(&self) -> Option<&Hit> {
        match self {
            Assist::Press(Goal::Click(hit))
            | Assist::Focus(Goal::Click(hit))
            | Assist::Step { goal: Goal::Click(hit), .. }
            | Assist::Slide { goal: Goal::Click(hit), .. }
            | Assist::Write { goal: Goal::Click(hit), .. } => Some(hit),
            _ => None,
        }
    }

    fn key(&self) -> Option<&WidgetKey> {
        match self {
            Assist::Select { key, .. } => Some(key),
            _ => self.hit().and_then(find::key_of),
        }
    }
}

impl Controller {
    pub(super) fn assist(&mut self, assist: Assist, scene: Scene) -> Vec<Message> {
        self.press = None;
        if self.question.is_some() {
            return self.assist_at_question(&assist, scene).into_iter().collect();
        }
        self.view.recording = None;
        if self.view.switcher.is_some() {
            return match &assist {
                Assist::Press(Goal::Click(hit)) => self.press_in_switcher(&Some(hit.clone())),
                _ => Vec::new(),
            };
        }
        self.view.shows_shortcuts = false;
        if let Some(Hit::PopupItem { index, .. }) = assist.hit() {
            return self.assist_in_popup(&assist, *index, scene).into_iter().collect();
        }
        let open = self.view.open.clone();
        let mut messages: Vec<Message> = self.finish_typed_day(scene).into_iter().collect();
        if open.is_some_and(|open| assist.hit() == Some(&Hit::Opener(open))) {
            return messages;
        }
        let is_in_box = assist.key().is_some_and(|key| key.window == DESKTOP);
        if self.view.agent_box.open && !is_in_box {
            self.click_beside_box(scene.desktop);
        }
        messages.extend(assist.hit().map(|hit| bring_to_front(hit, scene)).unwrap_or_default());
        messages.extend(match assist {
            Assist::Press(goal) => self.press_goal(goal, scene),
            Assist::Focus(goal) => self.focus_goal(goal, scene),
            Assist::Step { goal, up } => {
                let key = if up { Key::Up } else { Key::Down };
                self.slider_of(goal)
                    .and_then(|it| self.slider_key(key, &it, scene))
                    .into_iter()
                    .collect()
            }
            Assist::Slide { goal, value } => {
                let slid = self.slider_of(goal).and_then(|key| self.slide_to(&key, value, scene));
                slid.into_iter().collect()
            }
            Assist::Select { key, from, to } => {
                self.select_letters(key, from, to, scene);
                Vec::new()
            }
            Assist::Write { goal, text, replaces_all } => {
                self.write_in(goal, &text, replaces_all, scene)
            }
        });
        // Nothing holds a mouse button down.
        self.press = None;
        self.view.pressed = None;
        messages
    }

    /// Only an answer counts, and only after the person had time to read the question.
    fn assist_at_question(&mut self, assist: &Assist, scene: Scene) -> Option<Message> {
        let Some(Hit::Button(key)) = assist.hit() else { return None };
        let answer = [DENY, ALLOW, ALWAYS].into_iter().find(|answer| key.widget == *answer)?;
        if matches!(assist, Assist::Press(_)) {
            return self.answer(answer, scene);
        }
        self.view.focus = Some(key.clone());
        None
    }

    fn assist_in_popup(&mut self, assist: &Assist, index: usize, scene: Scene) -> Option<Message> {
        let popup = scene.layout.popup.as_ref()?;
        if matches!(assist, Assist::Press(_)) {
            return self.choose_in_popup(popup, index, scene);
        }
        let does = popup.items.get(index).map(|item| &item.does)?;
        match (&mut self.view.context, does) {
            (_, Does::Nothing) => {}
            (Some(menu), _) => menu.picked = Some(does.clone()),
            (None, _) => self.view.popup_item = Some(index),
        }
        None
    }

    fn press_goal(&mut self, goal: Goal, scene: Scene) -> Vec<Message> {
        let hit = match goal {
            Goal::Click(hit) => hit,
            Goal::Window(window) => return self.go_to_window(&window, scene),
            Goal::Dismiss(window) => return vec![os_message(&window, DISMISS, json!({}))],
            Goal::Letters { key, line, letters } => {
                let at = Spot { line, letter: letters.first().copied().unwrap_or(0) };
                self.select_letters(key, at, at, scene);
                return Vec::new();
            }
        };
        let once = Mods::default();
        match hit {
            Hit::Button(key) | Hit::Icon(key) | Hit::Checkbox { key, .. } => {
                let secret = self.hand_in_secret(&key, scene);
                if key.window != DESKTOP && !key.window.is_empty() {
                    self.view.focus = Some(key.clone());
                }
                secret.into_iter().chain(self.activate(&key, scene)).collect()
            }
            Hit::FeedRow { key, index, spot } => {
                self.press_on_feed(key, (index, spot), false, once, scene)
            }
            Hit::TitleButton { .. } => {
                self.press_title_button(hit, scene.now_ms).into_iter().collect()
            }
            // Pressing a text only means writing there. Its caret stays where it was.
            Hit::Document { .. } | Hit::Terminal { .. } | Hit::Slider(_) => {
                self.focus_goal(Goal::Click(hit), scene)
            }
            _ => self.press_on(hit, false, once, scene).into_iter().collect(),
        }
    }

    fn go_to_window(&mut self, window: &str, scene: Scene) -> Vec<Message> {
        self.view.focus.take_if(|focus| focus.window != window);
        bring_to_front(&Hit::Window { window: window.into() }, scene)
    }

    fn focus_goal(&mut self, goal: Goal, scene: Scene) -> Vec<Message> {
        let key = match goal {
            Goal::Window(window) => return self.go_to_window(&window, scene),
            Goal::Letters { key, .. } => key,
            Goal::Click(hit) => match find::key_of(&hit) {
                Some(key) => key.clone(),
                None => return Vec::new(),
            },
            Goal::Dismiss(_) => return Vec::new(),
        };
        // What a question in the box is about can only be read.
        let is_detail = key.window == DESKTOP
            && key.widget != BOX_INPUT
            && matches!(find::placed(scene.layout, &key), Some(it) if matches!(&*it.node, UiNode::Input { .. }));
        if self.view.focus.as_ref() != Some(&key) && !is_detail {
            self.scroll_into_view(&key, scene);
            self.focus_on(key);
        }
        Vec::new()
    }

    fn slider_of(&mut self, goal: Goal) -> Option<WidgetKey> {
        let Goal::Click(Hit::Slider(key)) = goal else { return None };
        self.view.focus = Some(key.clone());
        Some(key)
    }

    fn select_letters(&mut self, key: WidgetKey, from: Spot, to: Spot, scene: Scene) {
        self.view.focus = Some(key.clone());
        if matches!(find::node(scene.desktop, &key), Some(UiNode::Document { .. })) {
            if self.view.cell.is_none() {
                self.select_in_document(&key, Selection { from, to });
                return;
            }
        } else if let Some(Parts::Terminal(part)) =
            find::placed(scene.layout, &key).map(|placed| &placed.parts)
        {
            // The caret can only be in the line that is being typed.
            let before = part.text[..part.typed_at].chars().count();
            let Some(position) = to.letter.checked_sub(before) else { return };
            let anchor = from.letter.saturating_sub(before);
            self.view.caret = Caret { position, anchor, scrolled_away: false };
            return;
        }
        let (position, anchor) = (to.letter, from.letter);
        self.view.caret = Caret { position, anchor, scrolled_away: false };
    }

    fn write_in(
        &mut self,
        goal: Goal,
        text: &str,
        replaces_all: bool,
        scene: Scene,
    ) -> Vec<Message> {
        let mut messages = self.focus_goal(goal, scene);
        if replaces_all {
            self.view.caret = Caret { position: usize::MAX, anchor: 0, scrolled_away: false };
        }
        let written = self.text_for_document(text, scene).or_else(|| self.insert_text(text, scene));
        messages.extend(written.unwrap_or_default());
        messages
    }
}
