//! Adds up the calls to language models. Pure functions, without a clock.

use std::collections::BTreeMap;

use os_core::{CallStatus, LlmCall, Period, UsageReport, Used};

/// The days of the longest month.
const DAYS: usize = 31;
const HOURS: usize = 24;

/// `calls` are the ones of the month of `day`, which looks like `2026-12-25`. Each comes with its
/// local time, such as `2026-12-25 19:30`.
pub fn make(day: &str, calls: &[(String, LlmCall)]) -> UsageReport {
    // A blocked call was never made.
    let calls = calls.iter().filter(|(_, call)| call.usage.status != CallStatus::BudgetBlocked);
    let calls: Vec<_> = calls.map(|(time, call)| (time.as_str(), call)).collect();
    let today: Vec<_> = calls.iter().filter(|(time, _)| time.starts_with(day)).copied().collect();
    UsageReport {
        day: day.into(),
        today: period(&today, HOURS, |time| number(time, 11)),
        month: period(&calls, DAYS, |time| number(time, 8).saturating_sub(1)),
    }
}

/// The two digits at this place.
fn number(time: &str, at: usize) -> usize {
    time.get(at..at + 2).and_then(|digits| digits.parse().ok()).unwrap_or_default()
}

fn period(calls: &[(&str, &LlmCall)], count: usize, part_of: fn(&str) -> usize) -> Period {
    let mut parts = vec![0.0; count];
    for (time, call) in calls {
        if let Some(part) = parts.get_mut(part_of(time)) {
            *part += call.usage.cost_usd.unwrap_or_default();
        }
    }
    let calls: Vec<&LlmCall> = calls.iter().map(|(_, call)| *call).collect();
    Period {
        total: add_up(&calls),
        parts,
        windows: group(&calls, |call| &call.window_id),
        models: group(&calls, |call| &call.usage.model),
    }
}

fn group(calls: &[&LlmCall], name: fn(&LlmCall) -> &str) -> Vec<(String, Used)> {
    let mut groups: BTreeMap<&str, Vec<&LlmCall>> = BTreeMap::new();
    for call in calls {
        groups.entry(name(call)).or_default().push(call);
    }
    let mut groups: Vec<_> =
        groups.into_iter().map(|(name, calls)| (name.to_string(), add_up(&calls))).collect();
    // Of two that cost the same, such as nothing, the one with more tokens comes first.
    groups.sort_by(|(_, a), (_, b)| {
        b.cost_usd.total_cmp(&a.cost_usd).then(b.input_tokens.cmp(&a.input_tokens))
    });
    groups
}

/// The calls of one kind together. A blocked call was never made.
pub fn add_up(calls: &[&LlmCall]) -> Used {
    let mut used = Used { calls: calls.len() as u64, ..Used::default() };
    for call in calls {
        used.cost_usd += call.usage.cost_usd.unwrap_or_default();
        used.unpriced += u64::from(call.usage.cost_usd.is_none());
        used.input_tokens += call.usage.input_tokens;
        used.cached_tokens += call.usage.cached_tokens;
        used.output_tokens += call.usage.output_tokens;
    }
    // A failure can be very quick, and says nothing about the model.
    let answered = calls.iter().filter(|call| call.usage.status == CallStatus::Ok);
    let mut times: Vec<u64> = answered.map(|call| call.usage.latency_ms).collect();
    times.sort_unstable();
    used.latency_ms = [50, 95, 99].map(|percent| percentile(&times, percent));
    used
}

/// The smallest of these times within which so many percent of the answers came.
fn percentile(sorted: &[u64], percent: usize) -> u64 {
    let place = (sorted.len() * percent).div_ceil(100);
    sorted.get(place.saturating_sub(1)).copied().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use os_core::{Tier, Usage};

    use super::*;

    fn call(
        time: &str,
        window: &str,
        model: &str,
        cost: Option<f64>,
        ms: u64,
    ) -> (String, LlmCall) {
        let usage = Usage {
            tier: Tier::Architect,
            provider: "test".into(),
            model: model.into(),
            input_tokens: 100,
            cached_tokens: 60,
            cache_write_tokens: 0,
            output_tokens: 10,
            cost_usd: cost,
            first_token_ms: None,
            latency_ms: ms,
            status: CallStatus::Ok,
        };
        (time.into(), LlmCall { at_ms: 0, window_id: window.into(), task_id: None, usage })
    }

    #[test]
    fn today_is_a_part_of_the_month() {
        let mut blocked = call("2026-12-25 23:59", "notes", "large", Some(0.0), 0);
        blocked.1.usage.status = CallStatus::BudgetBlocked;
        let calls = [
            call("2026-12-01 00:10", "notes", "large", Some(1.0), 10),
            call("2026-12-25 00:10", "todo", "small", Some(0.25), 10),
            call("2026-12-25 23:59", "notes", "large", Some(0.5), 10),
            blocked,
        ];
        let UsageReport { today, month, .. } = make("2026-12-25", &calls);
        assert_eq!((today.total.calls, today.total.cost_usd), (2, 0.75));
        assert_eq!((today.parts.len(), today.parts[0], today.parts[23]), (24, 0.25, 0.5));
        assert_eq!((month.total.calls, month.total.cost_usd), (3, 1.75));
        assert_eq!((month.parts.len(), month.parts[0], month.parts[24]), (31, 1.0, 0.75));
        let names: Vec<_> = month.windows.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["notes", "todo"]);
        assert_eq!(month.models[0].1.calls, 2);
        assert_eq!((month.total.input_tokens, month.total.cached_tokens), (300, 180));
    }

    #[test]
    fn a_call_without_a_price_is_not_free() {
        let calls = [
            call("2026-12-25 10:00", "notes", "own", None, 10),
            call("2026-12-25 10:00", "notes", "large", Some(0.5), 10),
        ];
        let total = make("2026-12-25", &calls).today.total;
        assert_eq!((total.cost_usd, total.unpriced), (0.5, 1));
    }

    #[test]
    fn the_slowest_answers_show_in_the_last_numbers() {
        let mut calls: Vec<_> =
            (1..=100).map(|ms| call("2026-12-25 10:00", "notes", "large", None, ms)).collect();
        // Failures don't count.
        calls.push(call("2026-12-25 10:00", "notes", "large", None, 9999));
        calls[100].1.usage.status = CallStatus::Error;
        assert_eq!(make("2026-12-25", &calls).today.total.latency_ms, [50, 95, 99]);
        assert_eq!(make("2026-12-25", &calls[..1]).today.total.latency_ms, [1, 1, 1]);
        assert_eq!(make("2026-12-25", &[]).today.total.latency_ms, [0, 0, 0]);
    }
}
