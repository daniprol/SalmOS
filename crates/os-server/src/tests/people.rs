//! Handles, and the search for people.

use os_core::online::Leave;

use super::*;

impl World {
    fn keep(&self, person: &Person, card: &Card) -> (u16, String) {
        self.problem("PUT", &format!("/api/people/{}", card.handle), person.sign(card))
    }

    fn leave(&self, wish: Value) -> (u16, String) {
        self.problem("POST", "/api/people", wish)
    }

    fn owner(&self, handle: &str) -> Option<Value> {
        let found = self.people(handle).into_iter();
        found.map(|(card, _)| card).find(|it| it.handle == handle).map(|it| json!(it.key))
    }

    /// Who is found, with their accounts on GitHub.
    fn people(&self, words: &str) -> Vec<(Card, Option<String>)> {
        let (status, found) = self.ask("GET", &format!("/api/people?words={words}"), Value::Null);
        assert_eq!(status, 200, "{found}");
        let found: Vec<os_core::online::Found> = serde_json::from_value(found).unwrap();
        found
            .into_iter()
            .map(|it| (serde_json::from_str(&it.card.text).unwrap(), it.github))
            .collect()
    }
}

#[test]
fn the_first_key_gets_the_handle() {
    let world = World::new();
    let (ana, bob) = (Person::new(1), Person::new(2));
    assert_eq!(world.owner("ana"), None);
    assert_eq!(world.keep(&ana, &ana.card("ana")).0, 200);
    assert_eq!(world.owner("ana"), Some(json!(ana.key())));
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

#[test]
fn people_are_found_by_name_handle_and_account() {
    let world = World::new();
    let people = [("ana", "Ana Ruiz", "aruiz"), ("jo", "José Ruíz", ""), ("mariana", "M.", "")];
    for (number, (handle, name, login)) in (1..).zip(people) {
        let person = Person::new(number);
        let card = Card { name: name.into(), ..person.card(handle) };
        assert_eq!(world.keep(&person, &card).0, 200);
        if !login.is_empty() {
            world.sign_in(&person, number.into(), login);
        }
    }
    let found = |words: &str| -> Vec<String> {
        world.people(words).into_iter().map(|(card, _)| card.handle).collect()
    };
    assert_eq!(found("ana"), ["ana", "mariana"], "the exact one is the first");
    assert_eq!(found("jose"), ["jo"]);
    assert_eq!(found("RUIZ"), ["ana", "jo"]);
    assert_eq!(found("ruiz+jo"), ["jo"]);
    assert_eq!(found("ARuiz"), ["ana"]);
    assert_eq!(world.people("aruiz")[0].1.as_deref(), Some("aruiz"));
    assert_eq!(world.people("jose")[0].1, None);
    assert!(found("nobody").is_empty() && found("%25%25").is_empty());
    for words in ["", "words=", "words=a", "words=+a+"] {
        assert_eq!(world.problem("GET", &format!("/api/people?{words}"), Value::Null).0, 400);
    }
}

#[test]
fn a_person_deletes_their_own_card() {
    let world = World::new();
    let (ana, bob) = (Person::new(1), Person::new(2));
    world.keep(&ana, &ana.card("ana"));
    world.keep(&bob, &bob.card("bob"));
    let wish = |at_ms| Leave { leaves: "ana".into(), at_ms };
    assert_eq!(world.leave(bob.sign(wish(NOW))).0, 200, "it does not say whose card that is");
    assert!(world.owner("ana").is_some(), "only the key of Ana can delete it");
    let mut changed = bob.sign(wish(NOW));
    changed["key"] = json!(ana.key());
    assert_eq!(world.leave(changed).0, 401);
    assert_eq!(world.leave(ana.sign(wish(NOW - 6 * 60 * 1000))).0, 400);
    assert_eq!(world.leave(ana.sign(ana.card("ana"))).0, 400, "everybody can see a card");
    assert!(world.owner("ana").is_some());

    for _again in 0..2 {
        assert_eq!(world.leave(ana.sign(wish(NOW))).0, 200);
        assert_eq!(world.owner("ana"), None);
    }
    assert!(world.owner("bob").is_some());
    assert_eq!(world.keep(&bob, &bob.card("ana")).0, 200, "the handle is free");
}
