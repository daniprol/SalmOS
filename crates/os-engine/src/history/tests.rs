use os_core::{Actor, InMemoryEventStore};
use serde_json::{Value, json};

use super::*;

/// Records changes to one number per window, the way the runtime does.
struct Recorder {
    store: InMemoryEventStore,
    history: History,
}

impl Recorder {
    fn new() -> Self {
        let store = InMemoryEventStore::default();
        let history = History::load(&store, None).unwrap();
        Recorder { store, history }
    }

    /// Something happened at `at_ms` that made the app's number `model`.
    fn record(&mut self, message: &Message, at_ms: u64, from_timer: bool, model: i32) -> Step {
        let event = self.event(message, at_ms);
        let step = match from_timer {
            true => self.history.timer_step(&event, "Notes"),
            false => Step::new(&event, "Notes", false),
        };
        self.record_result(&step, message, at_ms, model);
        step
    }

    fn record_result(&mut self, step: &Step, message: &Message, at_ms: u64, model: i32) {
        let event = self.event(message, at_ms);
        let state = |model: i32| AppState { model: json!(model), patches: vec![] };
        self.history
            .record_app(
                &mut self.store,
                &event,
                &message.window_id,
                step,
                state(model - 1),
                state(model),
            )
            .unwrap();
    }

    fn event(&self, message: &Message, at_ms: u64) -> EventRecord {
        EventRecord { seq: at_ms, at_ms, message: message.clone() }
    }

    /// `(label, model after)` of every change. The store must agree.
    fn entries(&self) -> Vec<(String, Value)> {
        assert_eq!(self.store.changes().unwrap(), self.history.changes);
        let entry = |change: &Change| match &change.kind {
            ChangeKind::App { after, .. } => (change.label.clone(), after.model.clone()),
            ChangeKind::Reverted { .. } => (change.label.clone(), Value::Null),
            _ => unreachable!(),
        };
        self.history.changes.iter().map(entry).collect()
    }
}

fn message(actor: Actor, window_id: &str, msg_type: &str) -> Message {
    Message::new(actor, window_id, msg_type, json!({}))
}

fn typing(msg_type: &str) -> Message {
    Message::new(Actor::Human, "notes", msg_type, json!({ "value": "text" }))
}

#[test]
fn typing_without_a_pause_is_one_change() {
    let mut recorder = Recorder::new();
    recorder.record(&typing("body"), 1000, false, 1);
    recorder.record(&typing("body"), 2000, false, 2);
    recorder.record(&typing("body"), 3000, false, 3);
    assert_eq!(recorder.entries(), [("Notes: typed in body".to_string(), json!(3))]);

    recorder.record(&typing("body"), 9000, false, 4);
    recorder.record(&typing("title"), 9001, false, 5);
    assert_eq!(recorder.entries().len(), 3);
}

#[test]
fn a_result_belongs_to_the_step_that_asked_for_it() {
    let mut recorder = Recorder::new();
    let result = message(Actor::System, "files", "file_read");
    let step = recorder.record(&message(Actor::Human, "files", "open"), 1, false, 1);
    recorder.record_result(&step, &result, 2, 2);
    assert_eq!(recorder.entries(), [("Notes: open".to_string(), json!(2))]);

    let click = recorder.event(&message(Actor::Human, "files", "reload"), 3);
    recorder.record_result(&Step::new(&click, "Notes", false), &result, 4, 3);
    let expected = [("Notes: open", 2), ("Notes: reload", 3)];
    assert_eq!(recorder.entries(), expected.map(|(l, model)| (l.to_string(), json!(model))));
}

#[test]
fn a_clock_does_not_fill_the_history_or_end_the_undone_future() {
    let mut recorder = Recorder::new();
    let tick = message(Actor::Human, "clock", "tick");
    recorder.record(&tick, 1000, true, 1);
    recorder.record(&tick, 2000, true, 2);
    recorder.record(&message(Actor::Human, "notes", "save"), 2500, false, 1);
    recorder.record(&tick, 3000, true, 3);
    let expected = |ticks: i32| {
        [("Notes: tick".to_string(), json!(ticks)), ("Notes: save".to_string(), json!(1))]
    };
    assert_eq!(recorder.entries(), expected(2));

    recorder.history.position = 1;
    recorder.record(&tick, 4000, true, 4);
    assert_eq!(recorder.entries(), expected(2));
}

#[test]
fn a_timer_is_part_of_the_change_before_it_and_no_pause_in_typing() {
    let mut recorder = Recorder::new();
    recorder.record(&typing("body"), 1000, false, 1);
    recorder.record(&message(Actor::Human, "notes", "save"), 2000, true, 2);
    assert_eq!(recorder.entries(), [("Notes: typed in body".to_string(), json!(2))]);
    recorder.record(&typing("body"), 2600, false, 3);
    assert_eq!(recorder.entries().len(), 2, "1.6 seconds after the last key");

    recorder.record(&message(Actor::Human, "todo", "add"), 3000, false, 1);
    recorder.record(&message(Actor::Human, "notes", "save"), 3600, true, 4);
    assert_eq!(recorder.entries().len(), 3, "nobody has to undo what a clock did");
}

#[test]
fn a_result_is_part_of_its_step_also_after_a_file_was_written() {
    let mut recorder = Recorder::new();
    let step = recorder.record(&message(Actor::Human, "notes", "save"), 1, false, 1);
    recorder.record(&message(Actor::Human, "todo", "add"), 2, false, 5);
    recorder.record_result(&step, &message(Actor::System, "notes", "file_written"), 3, 2);
    let expected = [("Notes: save", 2), ("Notes: add", 5)];
    assert_eq!(recorder.entries(), expected.map(|(l, model)| (l.to_string(), json!(model))));
}

#[test]
fn a_late_result_does_not_bring_back_what_was_taken_back() {
    let mut recorder = Recorder::new();
    let step = recorder.record(&message(Actor::Human, "notes", "load"), 1, false, 1);
    recorder.record(&message(Actor::Human, "todo", "add"), 2, false, 5);
    let loaded = recorder.history.changes[0].clone();
    let kind = ChangeKind::Reverted { change: Box::new(loaded.kind.clone()), ago: 2 };
    let taken_back = Change { seq: 3, label: took_back_label(&loaded.label), kind, ..loaded };
    recorder.history.push(&mut recorder.store, taken_back).unwrap();
    recorder.record_result(&step, &message(Actor::System, "notes", "file_read"), 4, 2);
    let expected = [("Notes: load", json!(1)), ("Notes: add", json!(5))];
    let expected = expected.into_iter().chain([("Took back: Notes: load", Value::Null)]);
    assert_eq!(recorder.entries(), expected.map(|(l, it)| (l.into(), it)).collect::<Vec<_>>());
}

#[test]
fn a_long_history_forgets_whole_steps_at_its_start() {
    let mut recorder = Recorder::new();
    let add = |history: &mut History, store: &mut InMemoryEventStore, seq: u64| {
        let kind = ChangeKind::FileTrashed { path: "a".into(), trash_path: "b".into() };
        let (window_id, label) = ("notes".into(), "Deleted a".into());
        let change = Change {
            seq,
            at_ms: 0,
            actor: Actor::Human,
            window_id,
            label,
            why: None,
            run: None,
            kind,
        };
        history.push(store, change).unwrap();
    };
    // Two changes for each step, but the first step has only one.
    for number in 1..=MAX_CHANGES as u64 {
        add(&mut recorder.history, &mut recorder.store, number / 2);
    }
    assert_eq!(recorder.history.position(), MAX_CHANGES);
    add(&mut recorder.history, &mut recorder.store, 9999);
    assert_eq!(recorder.history.position(), MAX_CHANGES + 1 - 101);
    assert_eq!(recorder.store.changes().unwrap(), recorder.history.changes);
    assert_eq!(recorder.history.changes[0].seq, 51);
    assert_eq!(recorder.history.changes[1].seq, 51);
    let history = &recorder.history;
    assert_eq!((history.after(3), history.after(51)), (0, 2));
    assert_eq!(history.after(9999), history.position());
}

#[test]
fn a_change_that_took_long_belongs_to_its_step() {
    let mut recorder = Recorder::new();
    let mut steps = Vec::new();
    for (at, name) in [(1, "one"), (2, "two"), (3, "three")] {
        steps.push(recorder.record(&message(Actor::Human, name, "add"), at, false, 1));
    }
    let taken_back = |ago: usize| {
        let change = recorder.history.changes[0].kind.clone();
        ChangeKind::Reverted { change: Box::new(change), ago }
    };
    let (near, far) = (taken_back(1), taken_back(3));
    let Recorder { store, history } = &mut recorder;
    let like = |history: &History, seq: u64, kind: ChangeKind| Change {
        seq,
        kind,
        label: format!("late {seq}"),
        ..history.changes[0].clone()
    };
    // One takes back the third, the other one the second.
    history.push(store, like(history, 4, near)).unwrap();
    history.push(store, like(history, 5, far)).unwrap();
    let file = ChangeKind::PathMade { path: "docs".into(), kept: None };
    history.insert(store, like(history, 2, file)).unwrap();
    assert_eq!(history.position(), 6);
    let seqs: Vec<u64> = history.changes.iter().map(|change| change.seq).collect();
    assert_eq!(seqs, [1, 2, 2, 3, 4, 5]);
    let ago = |index: usize| match history.changes[index].kind {
        ChangeKind::Reverted { ago, .. } => ago,
        _ => 0,
    };
    assert_eq!((ago(4), ago(5)), (1, 4));
    assert_eq!(store.changes().unwrap(), history.changes);
}
