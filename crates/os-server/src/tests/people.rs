//! Handles.

use super::*;

impl World {
    fn keep(&self, person: &Person, card: &Card) -> (u16, String) {
        self.problem("PUT", &format!("/api/people/{}", card.handle), person.sign(card))
    }

    fn owner(&self, handle: &str) -> Option<Value> {
        let (status, card) = self.ask("GET", &format!("/api/people/{handle}"), Value::Null);
        (status == 200).then(|| card["key"].clone())
    }
}

#[test]
fn the_first_key_gets_the_handle() {
    let world = World::new();
    let (ana, bob) = (Person::new(1), Person::new(2));
    assert_eq!(world.owner("ana"), None);
    assert_eq!(world.keep(&ana, &ana.card("ana")).0, 200);
    assert_eq!(world.owner("Ana"), Some(json!(ana.key())));
    assert_eq!(world.keep(&bob, &bob.card("ana")), (409, "somebody else has this handle".into()));

    // An older card of the same person changes nothing back.
    let newer = Card { name: "Ana M.".into(), at_ms: NOW + 1, ..ana.card("ana") };
    assert_eq!((world.keep(&ana, &newer).0, world.keep(&ana, &ana.card("ana")).0), (200, 409));
}

#[test]
fn a_person_has_one_handle() {
    let world = World::new();
    let (ana, bob) = (Person::new(1), Person::new(2));
    world.keep(&ana, &ana.card("ana"));
    world.keep(&bob, &bob.card("bob"));
    assert_eq!(world.keep(&ana, &ana.card("bob")).0, 409);
    assert!(world.owner("ana").is_some(), "the old one stays when the new one is taken");
    assert_eq!(world.keep(&ana, &ana.card("ana-m")).0, 200);
    assert_eq!((world.owner("ana"), world.owner("ana-m").is_some()), (None, true));
}

#[test]
fn nobody_writes_the_card_of_somebody_else() {
    let world = World::new();
    let (ana, bob) = (Person::new(1), Person::new(2));
    assert!(world.keep(&bob, &ana.card("ana")).1.contains("somebody else"));
    let put = |card: Value| world.problem("PUT", "/api/people/ana", card);
    assert_eq!(put(ana.sign(ana.card("ana-2"))).0, 400);
    let mut changed = ana.sign(ana.card("ana"));
    changed["text"] = json!(changed["text"].as_str().unwrap().replace("Ana", "Eve"));
    assert_eq!(put(changed), (401, "the signature is wrong".into()));
    let mut no_key = ana.sign(ana.card("ana"));
    no_key["key"] = json!("x");
    assert_eq!(put(no_key).0, 401);
    world.wait(6 * 60 * 1000);
    assert!(put(ana.sign(ana.card("ana"))).1.contains("clock"));
    assert_eq!(world.owner("ana"), None);
}

#[test]
fn a_handle_is_simple() {
    let world = World::new();
    let ana = Person::new(1);
    for handle in ["a", "Ana", "an_a", &"a".repeat(31)] {
        assert_eq!(world.keep(&ana, &ana.card(handle)).0, 400, "{handle}");
    }
    let without_seal = Card { seal_key: "x".into(), ..ana.card("ana") };
    assert!(world.keep(&ana, &without_seal).1.contains("seal_key"));
}
