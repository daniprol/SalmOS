use os_core::{
    Actor, AppState, CallStatus, ChangeKind, InMemoryEventStore, Tier, ToolCall, ToolResult, Usage,
};
use serde_json::json;

use super::schema::{SCHEMA, SCHEMA_VERSION};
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
        actor: Actor::Remote("ana".into()),
        window_id: "notes".into(),
        label: label.into(),
        why: Some("because of a request".into()),
        run: Some("task-1".into()),
        kind: ChangeKind::App {
            before: AppState::default(),
            after: AppState { model: json!({ "n": 1 }), patches: vec!["x = 1".into()] },
        },
    }
}

fn step(task_id: &str, step: u32, result: Option<ToolResult>) -> JournalStep {
    let call = ToolCall::RunCommand { command: "ls".into(), network: false };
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
fn a_change_that_takes_back_another_one_comes_back_unchanged() {
    on_both_stores(|store| {
        let kind = ChangeKind::Reverted { change: Box::new(change("").kind), ago: 3 };
        let taken_back = Change { kind, ..change("Took back: one") };
        store.push_change(&taken_back).unwrap();
        assert_eq!(store.changes().unwrap(), [taken_back]);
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
fn old_events_and_changes_are_forgotten_and_the_rest_goes_on() {
    on_both_stores(|store| {
        for at in 0..5 {
            store.append(at, &message_from(Actor::Human, "save")).unwrap();
        }
        store.keep_events(2).unwrap();
        store.keep_events(9).unwrap();
        let seqs = |store: &dyn EventStore| -> Vec<u64> {
            store.events_since(0).unwrap().iter().map(|event| event.seq).collect()
        };
        assert_eq!(seqs(store), [4, 5]);
        assert_eq!(store.append(9, &message_from(Actor::Human, "save")).unwrap().seq, 6);

        for label in ["one", "two", "three", "four"] {
            store.push_change(&change(label)).unwrap();
        }
        store.drop_oldest_changes(2).unwrap();
        assert_eq!(labels(store), ["three", "four"]);
        store.truncate_changes(1).unwrap();
        store.push_change(&change("five")).unwrap();
        assert_eq!(labels(store), ["three", "five"]);
        store.drop_oldest_changes(9).unwrap();
        assert!(labels(store).is_empty());
    });
}

#[test]
fn timers_are_found_by_window_and_taken_in_portions() {
    on_both_stores(|store| {
        let message = |window_id: &str| Message::new(Actor::System, window_id, "tick", json!({}));
        let first = store.add_timer(1, &message("clock")).unwrap();
        let second = store.add_timer(2, &message("notes")).unwrap();
        let third = store.add_timer(3, &message("clock")).unwrap();
        assert_eq!(store.timers_of("clock").unwrap(), [first.clone(), third]);
        assert_eq!(store.next_timer_ms().unwrap(), Some(1));
        assert_eq!(store.take_due_timers(9, 1).unwrap(), [first]);
        assert_eq!(store.next_timer_ms().unwrap(), Some(2));
        store.remove_timers_of("clock").unwrap();
        assert_eq!(store.take_due_timers(9, 9).unwrap(), [second]);
        assert_eq!(store.next_timer_ms().unwrap(), None);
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

        assert_eq!(store.take_due_timers(99, 100).unwrap(), []);
        assert_eq!(store.take_due_timers(200, 100).unwrap(), [first, second, third]);
        assert_eq!(store.take_due_timers(200, 100).unwrap(), []);
        assert_eq!(store.take_due_timers(300, 100).unwrap(), [late]);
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
    store.take_due_timers(50, 100).unwrap();
    store.set_value("theme", &json!("mac")).unwrap();
    drop(store);

    let mut store = SqliteEventStore::open(&path).unwrap();
    assert_eq!(store.events_since(0).unwrap(), [event]);
    assert_eq!(store.append(6, &message).unwrap().seq, 2);
    assert_eq!(store.changes().unwrap(), [change("one")]);
    assert_eq!(store.unfinished_steps().unwrap(), [step("a", 1, None)]);
    assert_eq!(store.take_due_timers(1_000, 100).unwrap(), [timer]);
    assert_eq!(store.value("theme").unwrap(), Some(json!("mac")));
}

#[test]
fn a_file_from_version_1_gets_the_new_column_and_keeps_its_history() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("salmos.db");
    let db = Connection::open(&path).unwrap();
    db.execute_batch(&schema_up_to_3().replace(
        "    actor     TEXT NOT NULL,\n    window_id TEXT NOT NULL,\n    label",
        "    window_id TEXT NOT NULL,\n    label",
    ))
    .unwrap();
    let kind = r#"{"kind":"file_trashed","path":"a","trash_path":"b"}"#;
    for label in ["Deleted a", "Deleted a (the agent)"] {
        let sql =
            "INSERT INTO changes (seq, at_ms, window_id, label, kind) VALUES (1, 2, 'n', ?1, ?2)";
        db.execute(sql, [label, kind]).unwrap();
    }
    db.pragma_update(None, "user_version", 1).unwrap();
    drop(db);

    for _ in ["the first start", "the next one"] {
        let changes = SqliteEventStore::open(&path).unwrap().changes().unwrap();
        let actors: Vec<_> = changes.into_iter().map(|change| change.actor).collect();
        assert_eq!(actors, [Actor::Human, Actor::Agent("salmos".into())]);
    }
}

#[test]
fn a_file_from_version_2_can_store_calls_to_models() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("salmos.db");
    let db = Connection::open(&path).unwrap();
    db.execute_batch(&schema_up_to_3()).unwrap();
    db.execute("INSERT INTO settings VALUES ('theme', '\"mac\"')", []).unwrap();
    db.pragma_update(None, "user_version", 2).unwrap();
    drop(db);

    let mut store = SqliteEventStore::open(&path).unwrap();
    store.add_llm_call(&llm_call_at(5)).unwrap();
    drop(store);
    let store = SqliteEventStore::open(&path).unwrap();
    assert_eq!(store.llm_calls_since(0).unwrap(), [llm_call_at(5)]);
    assert_eq!(store.value("theme").unwrap(), Some(json!("mac")));
}

#[test]
fn a_file_from_version_3_keeps_its_history() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("salmos.db");
    let db = Connection::open(&path).unwrap();
    db.execute_batch(&schema_up_to_3()).unwrap();
    let old = Change { why: None, run: None, ..change("old") };
    let sql = "INSERT INTO changes (seq, at_ms, actor, window_id, label, kind)
        VALUES (7, 1000, 'remote:ana', 'notes', 'old', ?1)";
    db.execute(sql, [json!(old.kind).to_string()]).unwrap();
    db.pragma_update(None, "user_version", 3).unwrap();
    drop(db);

    SqliteEventStore::open(&path).unwrap().push_change(&change("new")).unwrap();
    let store = SqliteEventStore::open(&path).unwrap();
    assert_eq!(store.changes().unwrap(), [old, change("new")]);
}

#[test]
fn a_file_from_version_4_can_store_runs() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("salmos.db");
    let db = Connection::open(&path).unwrap();
    let without_run = SCHEMA.lines().filter(|line| !line.trim_start().starts_with("run "));
    db.execute_batch(&without_run.collect::<Vec<_>>().join("\n")).unwrap();
    db.pragma_update(None, "user_version", 4).unwrap();
    drop(db);

    let run = |id: &str, reply: &str| Run { id: id.into(), reply: reply.into(), ..Run::default() };
    let mut store = SqliteEventStore::open(&path).unwrap();
    store.push_change(&change("new")).unwrap();
    for run in [run("b", ""), run("a", "one"), run("c", ""), run("b", "two")] {
        store.put_run(&run).unwrap();
    }
    store.put_step(&step("c", 1, None)).unwrap();
    store.remove_run("c").unwrap();
    drop(store);
    let store = SqliteEventStore::open(&path).unwrap();
    assert_eq!(store.changes().unwrap(), [change("new")]);
    assert_eq!(store.runs().unwrap(), [run("b", "two"), run("a", "one")]);
    assert_eq!(store.steps("c").unwrap(), []);
}

/// The tables are the same, and version 0.5 can't read all that is in them from then on.
#[test]
fn a_file_from_version_5_gets_the_new_number() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("salmos.db");
    SqliteEventStore::open(&path).unwrap().push_change(&change("old")).unwrap();
    let db = Connection::open(&path).unwrap();
    db.pragma_update(None, "user_version", 5).unwrap();

    let store = SqliteEventStore::open(&path).unwrap();
    assert_eq!(store.changes().unwrap(), [change("old")]);
    let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0)).unwrap();
    assert_eq!(version, SCHEMA_VERSION);
}

/// The tables as they were before a change remembered why, and what led to it.
fn schema_up_to_3() -> String {
    let is_new =
        |line: &&str| ["why ", "run "].iter().any(|name| line.trim_start().starts_with(name));
    let lines = SCHEMA.lines().filter(|line| !is_new(line));
    lines.collect::<Vec<_>>().join("\n")
}

fn llm_call_at(at_ms: u64) -> LlmCall {
    let usage = Usage {
        tier: Tier::Architect,
        provider: "anthropic".into(),
        model: "large".into(),
        input_tokens: 1_200,
        cached_tokens: 1_000,
        cache_write_tokens: 100,
        output_tokens: 80,
        cost_usd: Some(0.0125),
        first_token_ms: None,
        latency_ms: 2_300,
        status: CallStatus::Ok,
    };
    LlmCall { at_ms, window_id: "notes".into(), task_id: Some("task-1".into()), usage }
}

#[test]
fn calls_to_models_come_back_unchanged_and_by_time() {
    on_both_stores(|store| {
        let mut unknown = llm_call_at(20);
        unknown.task_id = None;
        unknown.usage.tier = Tier::Bouncer;
        unknown.usage.cost_usd = None;
        unknown.usage.first_token_ms = Some(400);
        unknown.usage.status = CallStatus::BudgetBlocked;
        store.add_llm_call(&llm_call_at(10)).unwrap();
        store.add_llm_call(&unknown).unwrap();
        assert_eq!(store.llm_calls_since(10).unwrap(), [llm_call_at(10), unknown.clone()]);
        assert_eq!(store.llm_calls_since(11).unwrap(), [unknown]);
    });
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
    assert!(store.take_due_timers(10, 100).is_err());
    store.db.execute("UPDATE timers SET payload = '{}' WHERE id = 2", []).unwrap();
    assert_eq!(store.take_due_timers(10, 100).unwrap().len(), 2);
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
