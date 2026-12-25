//! The Usage window, from the first call to the limit.

use os_core::{CallStatus, LlmCall, Tier};

use super::*;
use crate::harness::MockBrain;

fn call(window: &str, model: &str, cost: Option<f64>) -> LlmCall {
    let usage = os_core::Usage {
        tier: Tier::Architect,
        provider: "test".into(),
        model: model.into(),
        input_tokens: 40_000,
        cached_tokens: 10_000,
        cache_write_tokens: 0,
        output_tokens: 1000,
        cost_usd: cost,
        first_token_ms: None,
        latency_ms: 2100,
        status: CallStatus::Ok,
    };
    LlmCall { at_ms: 1_000_000, window_id: window.into(), task_id: None, usage }
}

/// Usage after these calls.
fn usage_after(calls: &[LlmCall]) -> Desk {
    let mut desk = desk_with(&[], Some(Box::new(MockBrain::new(Vec::new()))));
    for call in calls {
        desk.os.note_costs(&call.window_id, None, vec![call.usage.clone()]);
    }
    desk.open("usage");
    desk
}

#[track_caller]
fn rows(desk: &mut Desk, table: &str) -> Vec<String> {
    match desk.window("usage").find(table) {
        Some(UiNode::Table { rows, .. }) => rows.iter().map(|row| row.join(" | ")).collect(),
        other => panic!("no table `{table}`: {other:?}"),
    }
}

#[test]
fn an_empty_window_says_what_it_is_for() {
    let mut desk = desk(&[]);
    desk.open("usage");
    assert!(desk.text("usage").contains("Nothing used yet"));
    desk.click("usage", "limits");
    assert!(desk.text("settings").contains("Who answers"));
}

#[test]
fn every_window_and_model_has_a_row_and_an_unknown_price_shows() {
    let mut desk = usage_after(&[
        call("notes", "large", Some(0.5)),
        call("notes-2", "small", Some(0.001)),
        call("notes", "own", None),
        call("desktop", "own", None),
    ]);
    let windows = rows(&mut desk, "window");
    assert_eq!(
        windows,
        [
            "Notes | 2 | 82 k | $0.50 + ?",
            "Notes | 1 | 41 k | <$0.01",
            "The whole desktop | 1 | 41 k | ?"
        ]
    );
    assert_eq!(rows(&mut desk, "model")[0], "large | 1 | 2.1 s | 2.1 s | 2.1 s | $0.50");
    let page = desk.text("usage");
    assert!(page.contains("own have no known price") && page.contains("25 %"), "{page}");

    let charts =
        |desk: &mut Desk| format!("{:?}", desk.window("usage")).contains("each hour today");
    assert!(charts(&mut desk));
    desk.act("usage", "period", Interaction::Pick(1));
    assert!(!charts(&mut desk));
}

#[test]
fn a_server_that_is_free_or_has_no_known_price_gets_no_chart() {
    let page = |cost| {
        let mut desk = usage_after(&[call("notes", "qwen", cost)]);
        desk.text("usage")
    };
    let (free, unknown) = (page(Some(0.0)), page(None));
    assert!(free.contains("$0.00") && !free.contains("each hour today"), "{free}");
    assert!(unknown.contains("Price unknown") && !unknown.contains("each hour"), "{unknown}");
}

#[test]
fn the_chosen_window_can_be_stopped() {
    let mut desk = usage_after(&[call("notes", "large", Some(0.5))]);
    let stop = |desk: &mut Desk| match desk.window("usage").find("stop") {
        Some(UiNode::Button { disabled, tip, .. }) => (!disabled, tip.clone()),
        other => panic!("{other:?}"),
    };
    assert!(!stop(&mut desk).0);
    desk.act("usage", "window", Interaction::Pick(0));
    assert_eq!(stop(&mut desk), (true, "Stop the agent's work in Notes".into()));
    desk.click("usage", "stop");
    let last = desk.os.events().last().unwrap();
    assert_eq!(
        (last.message.msg_type.as_str(), last.message.window_id.as_str()),
        ("os.cancel", "notes")
    );
}

#[test]
fn the_agent_can_be_paused_and_go_on() {
    let mut desk = usage_after(&[call("notes", "large", Some(0.5))]);
    desk.click("usage", "pause");
    assert!(desk.os.system_info().work.paused.is_some());
    assert!(format!("{:?}", desk.window("usage")).contains("Let the agent go on"));
    desk.click("usage", "pause");
    assert_eq!(desk.os.system_info().work.paused, None);
}

#[test]
fn a_reached_limit_can_be_lifted_for_today() {
    let mut desk = usage_after(&[call("notes", "large", Some(4.2))]);
    assert!(desk.text("usage").contains("Today's limit is 84 % used, so background work"));
    desk.os.note_costs("notes", None, vec![call("notes", "large", Some(1.0)).usage]);
    assert!(desk.text("usage").contains("so the agent waits until tomorrow"));
    desk.click("usage", "go_on");
    let page = desk.text("usage");
    assert!(page.contains("The agent goes on today anyway"), "{page}");
    assert!(desk.window("usage").find("go_on").is_none());
}
