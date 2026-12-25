use os_core::{Actor, AppState, ChangeKind, InMemoryEventStore, ToolCall, ToolResult};
use serde_json::json;

use super::*;

/// Runs the same checks against both stores, because they must behave the same.
fn on_both_stores(check: fn(&mut dyn EventStore)) {
    check(&mut InMemoryEventStore::default());
    check(&mut SqliteEventStore::in_memory().unwrap());
}

fn message_from(actor: Actor, msg_type: &str) -> Message {
    let payload = json!({ "text": "it's \"quoted\" ñ 🐟", "list": [1, 2.5, null, true] });
    Message::new(actor, "notes", msg_type, payload)
}

fn change(label: &str) -> Change {
    Change {
        seq: 7,
        at_ms: 1_000,
        window_id: "notes".into(),
        label: label.into(),
        kind: ChangeKind::App {
            before: AppState::default(),
            after: AppState { model: json!({ "n": 1 }), patches: vec!["x = 1".into()] },
        },
    }
}

fn step(task_id: &str, step: u32, result: Option<ToolResult>) -> JournalStep {
    let call = ToolCall::RunCommand { command: "ls".into() };
    JournalStep { task_id: task_id.into(), step, call, result }
}

fn labels(store: &dyn EventStore) -> Vec<String> {
    store.changes().unwrap().into_iter().map(|change| change.label).collect()
}

#[test]
fn events_get_growing_numbers_and_come_back_unchanged() {
    on_both_stores(|store| {
        let actors = [
            Actor::Human,
            Actor::System,
            Actor::Agent("claude".into()),
            Actor::Remote("dani:laptop".into()),
        ];
        let sent: Vec<EventRecord> = (0..)
            .zip(actors)
            .map(|(at, actor)| store.append(at, &message_from(actor, "save")).unwrap())
            .collect();
        assert_eq!(sent.iter().map(|event| event.seq).collect::<Vec<_>>(), [1, 2, 3, 4]);
        assert_eq!(store.events_since(0).unwrap(), sent);
        assert_eq!(store.events_since(2).unwrap(), sent[2..]);
        assert_eq!(store.events_since(4).unwrap(), []);
        assert_eq!(store.events_since(u64::MAX).unwrap(), []);
    });
}

#[test]
fn changes_are_replaced_after_an_undo() {
    on_both_stores(|store| {
        for label in ["one", "two", "three"] {
            store.push_change(&change(label)).unwrap();
        }
        store.truncate_changes(10).unwrap();
        assert_eq!(labels(store), ["one", "two", "three"]);
        store.truncate_changes(1).unwrap();
        store.push_change(&change("four")).unwrap();
        assert_eq!(store.changes().unwrap(), [change("one"), change("four")]);
        store.truncate_changes(0).unwrap();
        assert!(labels(store).is_empty());
    });
}

#[test]
fn a_finished_step_replaces_the_unfinished_one() {
    on_both_stores(|store| {
        let done = || Some(ToolResult::ok("files"));
        for task in ["b", "a"] {
            store.put_step(&step(task, 10, None)).unwrap();
            store.put_step(&step(task, 2, None)).unwrap();
        }
        store.put_step(&step("a", 10, done())).unwrap();
        assert_eq!(store.steps("a").unwrap(), [step("a", 2, None), step("a", 10, done())]);
        assert_eq!(store.steps("nobody").unwrap(), []);
        let unfinished = [step("a", 2, None), step("b", 2, None), step("b", 10, None)];
        assert_eq!(store.unfinished_steps().unwrap(), unfinished);
    });
}

#[test]
fn due_timers_are_taken_once_and_in_order() {
    on_both_stores(|store| {
        let message = message_from(Actor::Agent("claude".into()), "ring");
        let late = store.add_timer(300, &message).unwrap();
        let second = store.add_timer(200, &message).unwrap();
        let first = store.add_timer(100, &message).unwrap();
        let third = store.add_timer(200, &message).unwrap();
        let never = store.add_timer(u64::MAX, &message).unwrap();

        assert_eq!(store.take_due_timers(99).unwrap(), []);
        assert_eq!(store.take_due_timers(200).unwrap(), [first, second, third]);
        assert_eq!(store.take_due_timers(200).unwrap(), []);
        assert_eq!(store.take_due_timers(300).unwrap(), [late]);
        // Ids are not used again, even when there are no timers with a higher one left.
        assert_eq!(store.add_timer(400, &message).unwrap().id, never.id + 1);
    });
}

#[test]
fn values_can_be_set_and_replaced() {
    on_both_stores(|store| {
        assert_eq!(store.value("theme").unwrap(), None);
        store.set_value("theme", &json!("win95")).unwrap();
        store.set_value("theme", &json!({ "id": "mac" })).unwrap();
        assert_eq!(store.value("theme").unwrap(), Some(json!({ "id": "mac" })));
        store.set_value("theme", &Value::Null).unwrap();
        assert_eq!(store.value("theme").unwrap(), Some(Value::Null));
    });
}

#[test]
fn everything_is_still_there_after_reopening() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("new/folders/salmos.db");
    let message = message_from(Actor::Human, "save");

    let mut store = SqliteEventStore::open(&path).unwrap();
    let event = store.append(5, &message).unwrap();
    store.push_change(&change("one")).unwrap();
    store.put_step(&step("a", 1, None)).unwrap();
    let timer = store.add_timer(100, &message).unwrap();
    store.add_timer(50, &message).unwrap();
    store.take_due_timers(50).unwrap();
    store.set_value("theme", &json!("mac")).unwrap();
    drop(store);

    let mut store = SqliteEventStore::open(&path).unwrap();
    assert_eq!(store.events_since(0).unwrap(), [event]);
    assert_eq!(store.append(6, &message).unwrap().seq, 2);
    assert_eq!(store.changes().unwrap(), [change("one")]);
    assert_eq!(store.unfinished_steps().unwrap(), [step("a", 1, None)]);
    assert_eq!(store.take_due_timers(1_000).unwrap(), [timer]);
    assert_eq!(store.value("theme").unwrap(), Some(json!("mac")));
}

#[test]
fn a_file_from_a_newer_version_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("salmos.db");
    drop(SqliteEventStore::open(&path).unwrap());
    let db = Connection::open(&path).unwrap();
    db.pragma_update(None, "user_version", SCHEMA_VERSION + 1).unwrap();
    drop(db);

    let error = SqliteEventStore::open(&path).unwrap_err();
    assert!(error.to_string().contains("newer SalmOS"), "{error}");
}

#[test]
fn timers_stay_when_one_of_them_cannot_be_read() {
    let mut store = SqliteEventStore::in_memory().unwrap();
    store.add_timer(1, &message_from(Actor::Human, "ring")).unwrap();
    store.add_timer(2, &message_from(Actor::Human, "ring")).unwrap();
    store.db.execute("UPDATE timers SET payload = 'broken' WHERE id = 2", []).unwrap();
    assert!(store.take_due_timers(10).is_err());
    store.db.execute("UPDATE timers SET payload = '{}' WHERE id = 2", []).unwrap();
    assert_eq!(store.take_due_timers(10).unwrap().len(), 2);
}

#[test]
fn recent_events_are_found_without_reading_the_old_ones() {
    let store = SqliteEventStore::in_memory().unwrap();
    let plan: String = store
        .db
        .query_row(
            "EXPLAIN QUERY PLAN SELECT * FROM events WHERE seq > 1000 ORDER BY seq",
            [],
            |row| row.get(3),
        )
        .unwrap();
    assert!(plan.starts_with("SEARCH events USING INTEGER PRIMARY KEY"), "{plan}");
}
