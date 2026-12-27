//! The window: the globe at the left, and the cities with their hours at the right.

use jiff::ZonedDateTime;
use jiff::civil::DateTime;
use os_sdk::{Around, ButtonKind, IconName, PictureFit, TextStyle, UiNode, ui};

use crate::Model;
use crate::cities::{self, City, day_word, is_awake, moment};
use crate::globe::Globe;

/// As large as the space for it, before somebody changes the size of the window.
const GLOBE: (i32, i32) = (486, 460);
/// How far the slider goes, in minutes from now.
const REACH: f64 = 1440.0;
/// The picture with the hours of a city, in pixels.
const HOURS: (u32, u32) = (340, 12);

pub fn window(model: &Model, around: &Around) -> UiNode {
    let at_ms = around.now_ms as i64 + model.minutes * 60_000;
    let here = clock_here(at_ms, around);
    let left = globe(model, at_ms, here);
    let right = cities_list(model, around, at_ms, here);
    let mut window = ui::sized_window("Earth", (900, 580), vec![ui::split(0.54, left, right)]);
    if let UiNode::Window { flush, .. } = &mut window {
        *flush = true;
    }
    window
}

/// The clock on the wall of this computer.
fn clock_here(at_ms: i64, around: &Around) -> DateTime {
    let here = at_ms + i64::from(around.utc_offset) * 60_000;
    moment(here).to_zoned_datetime(jiff::tz::TimeZone::UTC).datetime()
}

fn globe(model: &Model, at_ms: i64, here: DateTime) -> UiNode {
    let center = (model.latitude, model.longitude);
    let pixels = Globe::new(GLOBE, center, at_ms as f64).draw(&model.places());
    let title = match model.minutes {
        0 => format!("Now, {}", here.strftime("%H:%M")),
        _ => here.strftime("%A, %H:%M").to_string(),
    };
    let is_moved = model.minutes != 0;
    let (w, h) = (GLOBE.0 as u32, GLOBE.1 as u32);
    ui::column(vec![
        ui::row(vec![
            ui::icon_button("west", IconName::Back, "Turn to the west"),
            ui::heading(title),
            UiNode::icon_button("now", IconName::Clock, "Back to now", is_moved),
            ui::icon_button("east", IconName::Forward, "Turn to the east"),
        ]),
        ui::slider("when", model.minutes as f64, (0.0, REACH), 15.0),
        // As wide as its side of the window, so that there is no frame around space.
        UiNode::BitmapBox { w, h, pixels, fit: PictureFit::Width, id: String::new() },
    ])
}

fn cities_list(model: &Model, around: &Around, at_ms: i64, here: DateTime) -> UiNode {
    let mut children = vec![ui::input("search", &model.search, "Add a city")];
    children.extend(cities::find(&model.search).into_iter().map(|city| {
        let name = city.full_name();
        link(&format!("add:{name}"), &name, TextStyle::Normal)
    }));
    let places = model.places();
    children.push(meeting(&places, around));
    children.extend(places.iter().map(|city| card(city, model, around, at_ms, here)));
    ui::scroll("cities", vec![ui::column(children)])
}

/// The hours in which everybody can talk.
fn meeting(places: &[City], around: &Around) -> UiNode {
    let Some(span) = cities::awake(places, around.now_ms) else {
        return ui::dim("There is no hour at which everybody is awake");
    };
    let clock = |minutes: i64| {
        clock_here(around.now_ms as i64 + minutes * 60_000, around).strftime("%H:%M").to_string()
    };
    let words = format!("Everybody is awake {} to {}", clock(span.start), clock(span.end));
    ui::row(vec![ui::text(words), ui::button("meet", "Show", ButtonKind::Normal)])
}

fn card(city: &City, model: &Model, around: &Around, at_ms: i64, here: DateTime) -> UiNode {
    let time = city.time(at_ms);
    let name = city.full_name();
    let day = day_word(time.date(), here.date());
    let note = format!("{day}, {}", difference(&time, around));
    ui::group(
        city.name,
        vec![
            ui::row(vec![
                ui::heading(time.strftime("%H:%M").to_string()),
                ui::dim(note),
                ui::icon_button(&format!("show:{name}"), IconName::Target, "Show on the globe"),
                ui::icon_button(&format!("remove:{name}"), IconName::Close, "Remove"),
            ]),
            hours(city, model, around),
        ],
    )
}

/// `+7 h`, seen from this computer.
fn difference(time: &ZonedDateTime, around: &Around) -> String {
    let minutes = time.offset().seconds() / 60 - around.utc_offset;
    let (hours, rest) = (minutes.abs() / 60, minutes.abs() % 60);
    let length = if rest == 0 { format!("{hours} h") } else { format!("{hours}:{rest:02} h") };
    match minutes {
        0 => "same time".into(),
        1.. => format!("+{length}"),
        _ => format!("−{length}"),
    }
}

/// The next 24 hours of a city, with a line where the slider is.
fn hours(city: &City, model: &Model, around: &Around) -> UiNode {
    let (width, height) = HOURS;
    let minutes = |x: u32| f64::from(x) / f64::from(width - 1) * REACH;
    let line = (model.minutes as f64 / REACH * f64::from(width - 1)) as i64;
    let row: Vec<u32> = (0..width)
        .map(|x| {
            if (i64::from(x) - line).abs() <= 1 {
                return 0xff5c48;
            }
            let time = city.time(around.now_ms as i64 + (minutes(x) * 60_000.0) as i64);
            match time.hour() {
                9..18 => 0xf6c35b,
                _ if is_awake(&time) => 0xb98a5a,
                _ => 0x26345c,
            }
        })
        .collect();
    let pixels = row.repeat(height as usize);
    UiNode::BitmapBox { w: width, h: height, pixels, fit: PictureFit::Width, id: String::new() }
}

fn link(id: &str, label: &str, style: TextStyle) -> UiNode {
    UiNode::Link { id: id.into(), label: label.into(), style }
}
