use os_sdk::{Around, Command, Message, UiNode};
use serde_json::{Value, json};

use crate::cities::{self, City, Span};
use crate::globe::Globe;
use crate::{Model, init, sun, update, view};

/// Noon in London on 21 June 2027.
const JUNE: u64 = 1_813_579_200_000;

fn around() -> Around {
    Around { now_ms: JUNE, utc_offset: 120, ..Around::default() }
}

fn send(model: &mut Model, msg_type: &str, payload: Value) -> Vec<Command> {
    let message = json!({ "actor": "human", "window_id": "earth", "msg_type": msg_type,
        "payload": payload });
    update(model, &serde_json::from_value::<Message>(message).unwrap(), &around())
}

#[test]
fn the_sun_is_where_it_should_be() {
    let (latitude, longitude) = sun::above(JUNE as f64);
    assert!((latitude - 23.4).abs() < 0.1, "{latitude}");
    // It is two minutes late in June.
    assert!((longitude - 0.45).abs() < 0.3, "{longitude}");
    let half_a_year = 183.0 * 86_400_000.0;
    assert!((sun::above(JUNE as f64 + half_a_year).0 + 23.4).abs() < 0.1);
}

#[test]
fn clocks_know_summer_time() {
    let hour = |name: &str| City::named(name).unwrap().time(JUNE as i64).hour();
    assert_eq!((hour("Madrid, Spain"), hour("Tokyo, Japan")), (14, 21));
    let winter = JUNE as i64 + 180 * 86_400_000;
    assert_eq!(City::named("Madrid, Spain").unwrap().time(winter).hour(), 13);
}

#[test]
fn a_meeting_is_when_nobody_sleeps() {
    let places = |names: &[&str]| -> Vec<City> {
        names.iter().map(|name| City::named(name).unwrap()).collect()
    };
    // Tokyo goes to bed in two hours, and Madrid gets up when it is 14:00 there.
    let both = places(&["Madrid, Spain", "Tokyo, Japan"]);
    assert_eq!(cities::awake(&both, JUNE), Some(Span { start: 17 * 60, end: 26 * 60 }));
    assert_eq!(cities::awake(&[], JUNE), None);
    let around_the_world =
        ["Auckland, New Zealand", "Madrid, Spain", "Los Angeles, United States of America"];
    let around_the_world = [&around_the_world[..], &["Tokyo, Japan", "São Paulo, Brazil"]].concat();
    assert_eq!(cities::awake(&places(&around_the_world), JUNE), None);
}

#[test]
fn a_city_is_found_and_added_once() {
    let mut model = init(&around());
    send(&mut model, "search", json!({ "value": "lisb" }));
    assert_eq!(cities::find(&model.search)[0].full_name(), "Lisbon, Portugal");
    for _ in 0..2 {
        send(&mut model, "search", json!({ "value": "lisb", "submit": true }));
    }
    assert_eq!((model.cities.len(), model.search.as_str()), (4, ""));
    assert!((model.longitude + 9.15).abs() < 0.1, "the globe shows it");
    send(&mut model, "remove", json!({ "arg": "Lisbon, Portugal" }));
    assert_eq!(model.cities.len(), 3);
}

#[test]
fn only_the_last_timer_goes_on() {
    let mut model = init(&around());
    let begun = send(&mut model, "opened", json!({}));
    assert!(matches!(&begun[..], [Command::Schedule { delay_ms: 60_000, .. }]));
    assert_eq!(send(&mut model, "minute", json!({ "timer": 1 })).len(), 1);
    assert!(send(&mut model, "minute", json!({ "timer": 0 })).is_empty());
}

#[test]
fn there_is_day_and_night_on_the_globe() {
    let size = 64;
    let brightness = |longitude: f64| {
        let picture = Globe::new((size, size), (0.0, longitude), JUNE as f64).draw(&[]);
        let middle = picture[(size * size / 2 + size / 2) as usize];
        middle.to_be_bytes().iter().map(|part| u32::from(*part)).sum::<u32>()
    };
    // Both are in the sea.
    assert!(brightness(-25.0) > 2 * brightness(-170.0));
}

#[test]
fn the_window_has_a_globe_and_a_card_for_each_city() {
    let view = view::window(&init(&around()), &around());
    assert!(matches!(&view, UiNode::Window { title, .. } if title == "Earth"));
    for id in ["when", "search", "meet", "show:Tokyo, Japan", "remove:Madrid, Spain"] {
        assert!(view.find(id).is_some(), "{id}");
    }
}
