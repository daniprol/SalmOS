//! The limits, with a brain that says what it costs. The clock starts in January 1970.

use std::sync::{Arc, Mutex};

use os_core::{
    CallStatus, Command, EventStore, IdeasState, InMemoryEventStore, Tier, ToolCall, Usage,
};
use serde_json::{Value, json};

use crate::harness::MockBrain;
use crate::harness::brains::Seen;
use crate::runtime::test_app::{SharedStore, TestDesk};

const LONG: std::time::Duration = std::time::Duration::from_secs(20);
const DAY_MS: u64 = 24 * 60 * 60 * 1000;

fn usage(cost: Option<f64>) -> Usage {
    Usage {
        tier: Tier::Architect,
        provider: "test".into(),
        model: "large".into(),
        input_tokens: 90,
        cached_tokens: 0,
        cache_write_tokens: 0,
        output_tokens: 10,
        cost_usd: cost,
        first_token_ms: None,
        latency_ms: 20,
        status: CallStatus::Ok,
    }
}

/// Every question costs this. The answer is always a look at the window, so a task goes on.
fn desk(store: Box<dyn EventStore>, cost: Option<f64>) -> (TestDesk, Arc<Mutex<Seen>>) {
    let look = vec![ToolCall::InspectUi { window_id: None, code_lines: None }];
    let done = vec![ToolCall::Reply { text: "Done.".into() }];
    let answers = [look, done].into_iter().cycle().take(40).collect();
    let brain = MockBrain::new(answers).with_usage(usage(cost));
    let seen = brain.seen();
    let mut desk = TestDesk::with_brain(store, Some(Box::new(brain)));
    desk.open("one");
    (desk, seen)
}

fn ask(desk: &mut TestDesk) -> String {
    desk.person("one", "os.ask", json!({ "prompt": "look" }));
    assert!(desk.os.run_until_idle(LONG));
    format!("{:?}", desk.os.agent_status().runs.last().unwrap().outcome)
}

fn set(desk: &mut TestDesk, key: &str, value: Value) {
    desk.person("desktop", "os.setting", json!({ "key": key, "value": value }));
}

fn asked(seen: &Arc<Mutex<Seen>>) -> usize {
    seen.lock().unwrap().requests.len()
}

#[test]
fn a_request_stops_at_the_limit_until_the_person_or_the_next_day_lets_it_go_on() {
    let (mut desk, seen) = desk(Box::new(InMemoryEventStore::default()), Some(1.0));
    set(&mut desk, "budget.daily_usd", json!(3.0));
    assert_eq!(ask(&mut desk), "Done");
    let stopped = ask(&mut desk);
    assert!(stopped.contains("Today's limit of $3.00 is reached"), "{stopped}");
    assert_eq!(asked(&seen), 3, "it stopped in the middle");
    let calls = desk.os.store().llm_calls_since(0).unwrap();
    assert_eq!(calls.last().unwrap().usage.status, CallStatus::BudgetBlocked);
    assert_eq!(desk.os.system_info().usage.today.total.calls, 3);

    let day = desk.os.system_info().usage.day;
    set(&mut desk, "budget.go_on", json!(day));
    let outcome = ask(&mut desk);
    assert!(!outcome.contains("limit"), "{outcome}");

    // The permission was for one day, and the new day has its own limit.
    desk.now.set(desk.now.get() + DAY_MS);
    desk.os.tick();
    let system = desk.os.system_info();
    assert_ne!(system.usage.day, day);
    assert_eq!(system.usage.today.total.calls, 0);
    assert!(!system.settings.budget.is_used_up(&system.usage));
}

#[test]
fn the_monthly_limit_counts_after_a_restart_too() {
    let store = SharedStore::default();
    let (mut first, _) = desk(Box::new(store.clone()), Some(30.0));
    set(&mut first, "budget.daily_usd", json!(0));
    ask(&mut first);
    drop(first);
    let (mut second, seen) = desk(Box::new(store), Some(30.0));
    let stopped = ask(&mut second);
    assert!(stopped.contains("This month's limit of $50.00 is reached"), "{stopped}");
    assert_eq!(asked(&seen), 0);
}

#[test]
fn one_request_has_a_limit_of_its_own_also_without_a_price() {
    let (mut desk, seen) = desk(Box::new(InMemoryEventStore::default()), None);
    set(&mut desk, "budget.request_tokens", json!(100));
    let stopped = ask(&mut desk);
    assert!(stopped.contains("used 100 tokens"), "{stopped}");
    assert_eq!(asked(&seen), 1);
    assert_eq!(desk.os.system_info().usage.today.total.unpriced, 1);
}

#[test]
fn only_work_in_the_background_gets_the_small_model_near_the_limit() {
    let (mut desk, seen) = desk(Box::new(InMemoryEventStore::default()), Some(0.5));
    set(&mut desk, "budget.daily_usd", json!(5.0));
    let later = Command::Schedule {
        delay_ms: 1000,
        msg_type: "run".into(),
        payload: json!({ "commands": [Command::AskAgent { prompt: "in the background".into(), input: None }] }),
    };
    let in_background = |desk: &mut TestDesk| {
        desk.run("one", later.clone());
        desk.now.set(desk.now.get() + 1000);
        assert!(desk.os.run_until_idle(LONG));
        let seen = seen.lock().unwrap();
        let last = seen.requests.last().unwrap();
        assert_eq!(last.prompt, "in the background");
        last.small_model
    };
    assert!(!in_background(&mut desk));
    (0..3).for_each(|_| drop(ask(&mut desk)));
    assert!(in_background(&mut desk), "4 of 5 dollars are used");
    set(&mut desk, "budget.daily_usd", json!(6.0));
    ask(&mut desk);
    assert!(!seen.lock().unwrap().requests.last().unwrap().small_model, "a person waits");
}

#[test]
fn ideas_count_and_stop_at_the_limit_too() {
    let (mut desk, seen) = desk(Box::new(InMemoryEventStore::default()), Some(1.0));
    set(&mut desk, "budget.daily_usd", json!(1.0));
    for _ in 0..2 {
        desk.person("one", "os.suggest", json!({}));
        assert!(desk.os.run_until_idle(LONG));
        assert_eq!(seen.lock().unwrap().wishes.len(), 1);
    }
    let IdeasState::Failed(why) = desk.os.agent_status().ideas.unwrap().state else {
        panic!("there are ideas")
    };
    assert!(why.contains("Today's limit of $1.00 is reached"), "{why}");
    assert_eq!(desk.os.store().llm_calls_since(0).unwrap().len(), 1);
}
