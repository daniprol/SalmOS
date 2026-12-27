//! Sealed letters.

use os_core::online::{Envelope, OpenBox};

use super::*;

fn letter(id: &str, to: &Person, at_ms: u64) -> Envelope {
    Envelope { id: id.into(), to: to.key(), at_ms, sealed: format!("sealed {id}") }
}

impl World {
    /// Somebody whom others can write to.
    fn person(&self, number: u8, handle: &str) -> Person {
        let person = Person::new(number);
        let card = person.sign(person.card(handle));
        assert_eq!(self.ask("PUT", &format!("/api/people/{handle}"), card).0, 200);
        person
    }

    fn send(&self, from: &Person, letter: &Envelope) -> (u16, String) {
        self.problem("POST", "/api/box", from.sign(letter))
    }

    /// The ids of what waits.
    fn open(&self, person: &Person, arrived: &[&str]) -> Vec<String> {
        let arrived = arrived.iter().map(|id| id.to_string()).collect();
        let order = OpenBox { at_ms: self.clock.load(Ordering::Relaxed), arrived };
        let (status, letters) = self.ask("POST", "/api/box/open", person.sign(order));
        assert_eq!(status, 200, "{letters}");
        let id = |signed: &Value| {
            let envelope: Value = serde_json::from_str(signed["text"].as_str().unwrap()).unwrap();
            envelope["id"].as_str().unwrap().to_string()
        };
        letters.as_array().unwrap().iter().map(id).collect()
    }
}

#[test]
fn a_letter_waits_until_it_arrived() {
    let world = World::new();
    let (ana, bob) = (world.person(1, "ana"), world.person(2, "bob"));
    // The second one says that it is older, and comes later all the same. The third came twice.
    for (id, at_ms) in [("one", NOW), ("two", NOW - 1000), ("two", NOW)] {
        assert_eq!(world.send(&bob, &letter(id, &ana, at_ms)).0, 200);
        world.wait(1);
    }
    assert!(world.open(&bob, &["one"]).is_empty());
    assert_eq!(world.open(&ana, &[]), ["one", "two"]);
    // The answer got lost, so she asks again.
    assert_eq!(world.open(&ana, &[]), ["one", "two"]);
    assert_eq!(world.open(&ana, &["one"]), ["two"]);
    assert!(world.open(&ana, &["two"]).is_empty());
}

#[test]
fn letters_go_only_to_people_who_are_here() {
    let world = World::new();
    let (ana, bob) = (world.person(1, "ana"), Person::new(2));
    assert_eq!(world.send(&ana, &letter("x", &bob, NOW)).0, 404);
    assert!(world.send(&ana, &letter("x", &ana, NOW - 6 * 60 * 1000)).1.contains("clock"));
    assert_eq!(world.send(&ana, &letter("", &ana, NOW)).0, 400);
    let mut changed = ana.sign(letter("x", &ana, NOW));
    changed["key"] = json!(bob.key());
    assert_eq!(world.problem("POST", "/api/box", changed).0, 401);
    let old = ana.sign(OpenBox { at_ms: NOW - 6 * 60 * 1000, arrived: Vec::new() });
    assert_eq!(world.problem("POST", "/api/box/open", old).0, 400);
}

#[test]
fn nobody_fills_the_server() {
    let world = World::new();
    let ana = world.person(1, "ana");
    for number in 0..200 {
        assert_eq!(world.send(&ana, &letter(&number.to_string(), &ana, NOW)).0, 200);
    }
    assert_eq!(world.send(&ana, &letter("more", &ana, NOW)).0, 507);
    assert_eq!(world.open(&ana, &[]).len(), 20);
    // After two weeks, the server forgets them.
    let later = 15 * 24 * 60 * 60 * 1000;
    world.wait(later);
    assert_eq!(world.send(&ana, &letter("new", &ana, NOW + later)).0, 200);
    assert_eq!(world.open(&ana, &[]), ["new"]);
}
