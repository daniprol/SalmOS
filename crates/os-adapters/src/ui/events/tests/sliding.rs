//! Sliders: the thumb follows at once, and the app hears of it once.

use super::*;
use crate::ui::layout::Parts;

/// A slider from 0 to 100 at 40, in a window that cannot scroll.
fn volume() -> Person {
    let slider = json!([
        { "type": "slider", "id": "volume", "value": 40, "step": 5 },
        { "type": "magic_bar", "value": "", "hint": "Ask", "busy": false }
    ]);
    person(vec![window("sound", [100, 100, 240, 100], slider)])
}

impl Person {
    fn volume(&mut self) -> f64 {
        self.look_at(&key("sound", "volume"), |placed| match &placed.parts {
            Parts::Slider(part) => part.value,
            _ => panic!("not a slider"),
        })
    }

    fn app_sets_volume(&mut self, volume: f64) {
        let UiNode::Window { children, .. } = &mut self.desktop.windows[0] else { return };
        let UiNode::Slider { value, .. } = &mut children[0] else { return };
        *value = volume;
    }
}

fn slides_to(value: i32) -> Message {
    Message::new(Actor::Human, "sound", "volume", json!({ "value": value }))
}

#[test]
fn a_slide_sends_one_message_when_it_ends() {
    let mut person = volume();
    let line = person.rect("sound", "volume");
    let y = line.y + line.h / 2;
    assert_eq!(person.presses_mouse(line.x + line.w / 2, y), []);
    assert_eq!(person.volume(), 50.0, "a click on the line brings the thumb there");
    person.moves(line.right() + 50, y + 80);
    assert_eq!(person.volume(), 100.0, "the mouse may leave the slider");
    assert_eq!(person.releases_mouse(line.right() + 50, y + 80), [slides_to(100)]);

    assert_eq!(person.volume(), 100.0, "a host far away needs a moment");
    person.app_sets_volume(90.0);
    assert_eq!(person.volume(), 90.0, "the app has the last word");
    assert_eq!(person.clicks_at(line.right() - 1, y), [slides_to(100)]);
    person.now_ms += 2000;
    assert_eq!(person.volume(), 90.0, "an app that ignores it wins too");
}

#[test]
fn the_keys_move_a_slider_by_steps() {
    let mut person = volume();
    person.controller.focus_on(key("sound", "volume"));
    assert_eq!(person.presses(Key::Right), [slides_to(45)]);
    assert_eq!(person.presses(Key::Up), [slides_to(50)], "it does not wait for the app");
    assert_eq!(person.presses(Key::Home), [slides_to(0)]);
    assert_eq!(person.presses(Key::Left), [], "it is at the end");
    assert_eq!(person.presses(Key::End), [slides_to(100)]);
}

#[test]
fn a_question_interrupts_a_slide() {
    let mut person = volume();
    let line = person.rect("sound", "volume");
    person.presses_mouse(line.x, line.y + 5);
    person.desktop.permission = Some(node(json!({
        "type": "permission", "id": "q", "actor": "agent:a", "action": "May I?", "detail": ""
    })));
    assert_eq!(person.volume(), 40.0);
    assert_eq!(person.releases_mouse(line.x, line.y + 5), []);
}
