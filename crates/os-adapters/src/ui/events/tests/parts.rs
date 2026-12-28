//! A date field with its calendar, the line between two sides, tabs that can be closed, and charts.

use os_core::Date;

use super::*;
use crate::ui::context_menu::Does;
use crate::ui::layout::Parts;

fn trip(children: Value) -> Person {
    let mut person = person(vec![window("trip", [40, 20, 460, 380], children)]);
    person.controller.view.today = Date::read("2026-12-28");
    person
}

fn date_field(value: &str) -> Person {
    trip(json!([
        { "type": "date_input", "id": "start", "value": value, "placeholder": "Any day",
          "min": "2026-06-10", "max": "2027-04-20" },
        { "type": "button", "id": "save", "label": "Save" }
    ]))
}

impl Person {
    /// Clicks what this item of the calendar does.
    fn clicks_in_calendar(&mut self, does: Does) -> Vec<Message> {
        let place = |layout: &ScreenLayout| {
            let items = &layout.popup.as_ref().unwrap().items;
            items.iter().find(|item| item.does == does).unwrap().rect
        };
        let rect = self.see(|_, _, layout| place(layout));
        self.waits();
        self.clicks_at(rect.x + rect.w / 2, rect.y + rect.h / 2)
    }

    /// The month that shows, or nothing when no calendar is open.
    fn month(&mut self) -> String {
        self.see(|_, _, layout| {
            let calendar = layout.popup.as_ref().and_then(|popup| popup.calendar.as_ref());
            calendar.map_or(String::new(), |calendar| calendar.month.0.clone())
        })
    }
}

#[test]
fn a_day_is_chosen_with_the_mouse() {
    let mut person = date_field("2027-01-15");
    assert_sent(&person.clicks("trip", "start"), &[]);
    assert_eq!(person.month(), "January 2027");
    assert_sent(&person.clicks_in_calendar(Does::Month(1)), &[]);
    assert_eq!(person.month(), "February 2027");
    let chosen = person.clicks_in_calendar(Does::Day("2027-02-09".into()));
    assert_sent(&chosen, &[r#"trip start {"value":"2027-02-09"}"#]);
    assert_eq!(person.month(), "");
    // The next time it begins with the chosen day again.
    person.waits();
    person.clicks("trip", "start");
    assert_eq!(person.month(), "January 2027");
    // The same day again is no news.
    assert_sent(&person.clicks_in_calendar(Does::Day("2027-01-15".into())), &[]);
    person.waits();
    person.clicks("trip", "start");
    assert_sent(
        &person.clicks_in_calendar(Does::Day(String::new())),
        &[r#"trip start {"value":""}"#],
    );
}

#[test]
fn a_day_is_chosen_with_the_keyboard() {
    let mut person = date_field("");
    person.controller.view.focus = Some(key("trip", "start"));
    person.presses(Key::Enter);
    assert_eq!(person.month(), "December 2026");
    for pressed in [Key::PageDown, Key::Down, Key::Right, Key::Up] {
        assert_sent(&person.presses(pressed), &[]);
    }
    assert_eq!(person.month(), "January 2027");
    assert_sent(&person.presses(Key::Enter), &[r#"trip start {"value":"2027-01-29"}"#]);
    person.presses(Key::Down);
    assert_sent(&person.presses(Key::Escape), &[]);
    assert_eq!(
        (person.month(), person.view().focus.clone()),
        (String::new(), Some(key("trip", "start")))
    );
}

#[test]
fn a_calendar_stays_between_the_first_and_the_last_day() {
    let mut person = date_field("2027-04-18");
    person.clicks("trip", "start");
    for _ in 0..9 {
        person.presses(Key::Right);
    }
    assert_eq!(person.view().day, Date::read("2027-04-20"));
    let can = |person: &mut Person, does: Does| {
        person.see(|_, _, layout| {
            layout.popup.as_ref().unwrap().items.iter().any(|item| item.does == does)
        })
    };
    assert!(can(&mut person, Does::Day("2027-04-20".into())));
    assert!(!can(&mut person, Does::Day("2027-04-21".into())));
    assert!(!can(&mut person, Does::Month(1)) && can(&mut person, Does::Month(-1)));
}

#[test]
fn a_day_can_be_typed() {
    let mut person = date_field("2027-01-15");
    person.clicks("trip", "start");
    assert_sent(&person.types("9 feb"), &[]);
    assert_eq!(person.month(), "February 2027");
    assert_sent(&person.presses(Key::Enter), &[r#"trip start {"value":"2027-02-09"}"#]);
    assert_eq!((person.month(), &*person.view().typed_day), (String::new(), ""));
    // The first letter opens the calendar. Tab goes on and keeps the day.
    person.types("3/4/2027");
    assert_eq!(person.month(), "April 2027");
    assert_sent(&person.presses(Key::Tab), &[r#"trip start {"value":"2027-04-03"}"#]);
    // A click elsewhere keeps it too, and still does what it is for.
    let mut person = trip(json!([
        { "type": "button", "id": "save", "label": "Save" },
        { "type": "date_input", "id": "start", "value": "" }
    ]));
    person.clicks("trip", "start");
    person.types("1.3.2027");
    let messages = person.clicks("trip", "save");
    assert_sent(&messages, &[r#"trip start {"value":"2027-03-01"}"#, "trip save {}"]);
}

#[test]
fn only_a_day_that_the_field_takes_can_be_typed() {
    let mut person = date_field("");
    person.clicks("trip", "start");
    // Before the first day, so Enter waits for a better one. Escape forgets it.
    person.types("24/12/1990");
    assert_sent(&person.presses(Key::Enter), &[]);
    assert_eq!(person.month(), "December 2026");
    person.presses(Key::Backspace);
    assert_eq!(person.view().typed_day, "24/12/199");
    assert_sent(&person.presses(Key::Escape), &[]);
    assert_eq!(person.view().typed_day, "");
    // "10 feb" was over in 2026 before the first day of this field.
    person.types("10 feb");
    assert_sent(&person.presses(Key::Enter), &[r#"trip start {"value":"2027-02-10"}"#]);
}

fn two_sides(id: &str) -> Person {
    trip(json!([{
        "type": "split_pane", "id": id, "ratio": 0.5,
        "left": { "type": "table", "id": "trips", "headers": ["Trip"], "rows": [["Rome"], ["Oslo"]] },
        "right": { "type": "input", "id": "notes", "value": "", "rows": 4 }
    }]))
}

/// Where the right side begins.
fn right_side(person: &mut Person) -> i32 {
    person.rect("trip", "notes").x
}

fn line_of(person: &mut Person) -> (i32, i32) {
    let line = person.see(|_, _, layout| {
        layout.all().find_map(|placed| match &placed.parts {
            Parts::Split(part) => Some(part.line),
            _ => None,
        })
    });
    let line = line.unwrap();
    (line.x, line.y + line.h / 2)
}

#[test]
fn the_line_between_two_sides_can_be_dragged() {
    let mut person = two_sides("");
    let (before, at) = (right_side(&mut person), line_of(&mut person));
    assert_sent(&person.drags(at, (at.0 + 60, at.1)), &[]);
    assert_eq!(right_side(&mut person), before + 60);
    // Neither side can be pushed out of the window.
    let at = line_of(&mut person);
    person.waits();
    person.drags(at, (5000, at.1));
    assert!(right_side(&mut person) < 440);
    // Two clicks put it back.
    let at = line_of(&mut person);
    person.waits();
    person.clicks_at(at.0, at.1);
    person.clicks_at(at.0, at.1);
    assert_eq!(right_side(&mut person), before);
}

#[test]
fn an_app_hears_of_the_line_when_it_wants_to() {
    let mut person = two_sides("wide");
    let at = line_of(&mut person);
    let messages = person.drags(at, (at.0 + 45, at.1));
    let [message] = &messages[..] else { panic!("one message: {messages:?}") };
    let ratio = message.payload["value"].as_f64().unwrap();
    assert!(message.msg_type == "wide" && ratio > 0.55 && ratio < 0.65, "{ratio}");
    let dragged = right_side(&mut person);
    // The app keeps it, and later has another idea.
    for (said, is_same) in [(ratio, true), (0.3, false)] {
        let UiNode::Window { children, .. } = &mut person.desktop.windows[0] else { panic!() };
        let UiNode::SplitPane { ratio, .. } = &mut children[0] else { panic!() };
        *ratio = said as f32;
        assert_eq!(right_side(&mut person) == dragged, is_same, "{said}");
    }
}

#[test]
fn a_cross_closes_its_tab() {
    let tabs = json!([{
        "type": "tabs", "id": "files", "labels": ["a.rs", "b.rs"], "closable": true, "children": []
    }]);
    let mut person = trip(tabs);
    let (tab, cross) = person.look_at(&key("trip", "files"), |placed| match &placed.parts {
        Parts::Tabs(part) => (part.tabs[1], part.crosses[1]),
        _ => panic!("no tabs"),
    });
    assert_sent(&person.clicks_at(cross.x + 5, cross.y + 5), &[r#"trip files {"close":1}"#]);
    person.waits();
    assert_sent(&person.clicks_at(tab.x + 6, tab.y + 8), &[r#"trip files {"index":1}"#]);
    person.waits();
    // Whoever lets go somewhere else has changed their mind.
    assert_sent(&person.drags((cross.x + 5, cross.y + 5), (cross.x - 40, cross.y + 5)), &[]);
    assert_sent(&person.presses(Key::Delete), &[r#"trip files {"close":0}"#]);
}

#[test]
fn a_chart_says_its_numbers_and_what_was_clicked() {
    let chart = |id: &str| {
        json!([{
            "type": "chart", "id": id, "kind": "bars", "labels": ["May", "June"], "series": [
                { "label": "Income", "values": [1240, 900.5] },
                { "label": "Costs", "values": [800, 850] }
            ]
        }])
    };
    for (id, sent) in [("", vec![]), ("money", vec![r#"trip money {"index":1,"series":1}"#])] {
        let mut person = trip(chart(id));
        let plot = person.see(|_, _, layout| {
            let mut charts = layout.all().filter_map(|placed| match &placed.parts {
                Parts::Chart(plot) => Some(*plot),
                _ => None,
            });
            charts.next().unwrap()
        });
        let at = (plot.right() - 10, plot.bottom() - 5);
        assert_sent(&person.clicks_at(at.0, at.1), &sent);
        let tip = person.see(|_, _, layout| layout.tooltip.as_ref().unwrap().text.clone());
        assert_eq!(tip, "June: Income 900.5, Costs 850");
        person.moves(plot.x, 5);
        assert!(person.see(|_, _, layout| layout.tooltip.is_none()));
    }
}
