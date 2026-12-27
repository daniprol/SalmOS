//! Earth: a globe with day and night as they are now, and the time in the cities that you choose. It finds
//! the hours in which nobody of them sleeps.
//!
//! It is the example for an app in WebAssembly, because it does what Lua can't: it computes each pixel of
//! the globe, and it uses a crate of others for the rules of all time zones.
//!
//! - [`globe`]: draws the picture.
//! - [`cities`]: 2,900 cities, and what their clocks show.
//! - [`view`]: the window.

mod cities;
mod globe;
mod sun;
#[cfg(test)]
mod tests;
mod view;

use os_sdk::{About, Around, Command, IconName, Message, run};
use serde::{Deserialize, Serialize};
use serde_json::json;

use cities::City;

const MAX_CITIES: usize = 8;
/// How far the globe turns with a button.
const TURN: f64 = 30.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Model {
    /// Such as `Tokyo, Japan`.
    pub cities: Vec<String>,
    /// The place in the middle of the globe.
    pub latitude: f64,
    pub longitude: f64,
    /// How many minutes from now the globe and the clocks show.
    pub minutes: i64,
    /// What the person types to find a city.
    pub search: String,
    /// Counts the starts, so that only one timer goes on.
    pub timer: u64,
}

fn main() {
    run(ABOUT, init, update, view::window);
}

pub const ABOUT: About = About {
    title: "Earth",
    icon: Some(IconName::Globe),
    may: &[],
    messages: &["opened", "minute"],
    fields: &[],
    remember: &["cities", "latitude", "longitude"],
};

pub fn init(around: &Around) -> Model {
    let cities = ["Madrid, Spain", "New York, United States of America", "Tokyo, Japan"];
    Model {
        cities: cities.map(String::from).to_vec(),
        latitude: 25.0,
        // Where the clocks show what they show here.
        longitude: f64::from(around.utc_offset) / 4.0,
        minutes: 0,
        search: String::new(),
        timer: 0,
    }
}

pub fn update(model: &mut Model, message: &Message, around: &Around) -> Vec<Command> {
    let arg = message.text("arg").unwrap_or_default();
    match message.msg_type.as_str() {
        "opened" => {
            model.timer += 1;
            return vec![next_minute(model, around)];
        }
        "minute" if message.payload["timer"] == model.timer => {
            return vec![next_minute(model, around)];
        }
        "when" => model.minutes = message.payload["value"].as_f64().unwrap_or(0.0) as i64,
        "now" => model.minutes = 0,
        "meet" => {
            if let Some(span) = cities::awake(&model.places(), around.now_ms) {
                model.minutes = span.start;
            }
        }
        "west" => model.longitude = turned(model.longitude - TURN),
        "east" => model.longitude = turned(model.longitude + TURN),
        "search" => {
            model.search = message.text("value").unwrap_or_default().into();
            if message.payload["submit"] == true
                && let Some(city) = cities::find(&model.search).first()
            {
                model.add(city);
            }
        }
        "add" => {
            if let Some(city) = City::named(arg) {
                model.add(&city);
            }
        }
        "remove" => model.cities.retain(|city| city != arg),
        "show" => {
            if let Some(city) = City::named(arg) {
                model.turn_to(&city);
            }
        }
        _ => {}
    }
    Vec::new()
}

/// The clocks go on when a new minute begins.
fn next_minute(model: &Model, around: &Around) -> Command {
    let payload = json!({ "timer": model.timer });
    let delay_ms = 60_000 - around.now_ms % 60_000;
    Command::Schedule { delay_ms, msg_type: "minute".into(), payload }
}

/// Stays between -180 and 180.
fn turned(longitude: f64) -> f64 {
    (longitude + 180.0).rem_euclid(360.0) - 180.0
}

impl Model {
    pub fn places(&self) -> Vec<City> {
        self.cities.iter().filter_map(|name| City::named(name)).collect()
    }

    fn add(&mut self, city: &City) {
        let name = city.full_name();
        if !self.cities.contains(&name) && self.cities.len() < MAX_CITIES {
            self.cities.push(name);
        }
        self.search.clear();
        self.turn_to(city);
    }

    fn turn_to(&mut self, city: &City) {
        // A little to the side looks more like a globe than a map does.
        (self.latitude, self.longitude) = (city.latitude * 0.6, city.longitude);
    }
}
