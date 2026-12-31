//! Remembers what the calls to language models cost, and stops the agent at the limits of the person.
//! The numbers for people are made in [`report`].

mod report;
#[cfg(test)]
mod tests;

use std::iter::zip;

use os_core::{CallStatus, LlmCall, OsError, Run, Tier, Usage, UsageReport, tr, tr_with};

use crate::lua::local_times;
use crate::runtime::Runtime;

/// Longer than every month.
const MONTH_MS: u64 = 32 * 24 * 60 * 60 * 1000;
/// Every time zone starts its days at a multiple of this.
const QUARTER_MS: u64 = 15 * 60 * 1000;

/// The calls of this month.
#[derive(Default)]
pub(crate) struct Ledger {
    /// Each with the local time, such as `2026-12-25 19:30`.
    calls: Vec<(String, LlmCall)>,
    pub report: UsageReport,
    /// The quarter of an hour in which somebody last looked at the date.
    quarter: Option<u64>,
}

impl Runtime {
    /// Stores the calls that a job made, also when nobody waits for its answer anymore.
    /// `task_id` is `None` for a suggestion.
    pub(crate) fn note_costs(&mut self, window_id: &str, task_id: Option<&str>, usage: Vec<Usage>) {
        if usage.is_empty() {
            return;
        }
        if let Err(error) = self.add_calls(window_id, task_id, usage) {
            self.show_error("", error.to_string());
        }
    }

    fn add_calls(
        &mut self,
        window_id: &str,
        task_id: Option<&str>,
        usage: Vec<Usage>,
    ) -> Result<(), OsError> {
        self.look_at_date()?;
        let at_ms = (self.clock)();
        let time = local_times(&[at_ms])?.remove(0);
        for usage in usage {
            let (window_id, task_id) = (window_id.into(), task_id.map(String::from));
            let call = LlmCall { at_ms, window_id, task_id, usage };
            let stored = self.store.add_llm_call(&call);
            self.harness.ledger.calls.push((time.clone(), call));
            stored?;
        }
        self.make_report();
        if let Some(id) = task_id {
            let calls = self.harness.ledger.calls.iter().map(|(_, call)| call);
            let is_ours = |call: &&LlmCall| {
                call.task_id.as_deref() == Some(id)
                    && call.usage.status != CallStatus::BudgetBlocked
            };
            let calls = calls.filter(is_ours);
            let used = report::add_up(&calls.collect::<Vec<_>>());
            self.change_run(id, |run| run.used = used);
        }
        Ok(())
    }

    /// Starts a new page for a new day or month. Cheap, because the date is only looked up when it
    /// can have changed.
    pub(crate) fn look_at_date(&mut self) -> Result<(), OsError> {
        let now = (self.clock)();
        let quarter = Some(now / QUARTER_MS);
        if self.harness.ledger.quarter == quarter {
            return Ok(());
        }
        self.harness.ledger.quarter = quarter;
        let time = local_times(&[now])?.remove(0);
        let day = time.split(' ').next().unwrap_or_default();
        if self.harness.ledger.report.day != day {
            let calls = self.store.llm_calls_since(now.saturating_sub(MONTH_MS))?;
            let moments: Vec<u64> = calls.iter().map(|call| call.at_ms).collect();
            let calls = zip(local_times(&moments)?, calls);
            let ledger = &mut self.harness.ledger;
            ledger.calls = calls.filter(|(time, _)| time[..7] == day[..7]).collect();
            ledger.report.day = day.into();
            self.make_report();
        }
        Ok(())
    }

    fn make_report(&mut self) {
        let Ledger { calls, report, .. } = &mut self.harness.ledger;
        *report = report::make(&report.day, calls);
        self.version += 1;
    }

    /// Whether the agent may ask a language model now. The error is for the person.
    pub(super) fn check_budget(&mut self) -> Result<(), String> {
        self.look_at_date().map_err(|error| error.to_string())?;
        let (budget, report) = (&self.settings.budget, &self.harness.ledger.report);
        if !budget.is_used_up(report) {
            return Ok(());
        }
        let (limit, when) = match budget.used(report) {
            [_, month] if month >= 1.0 => (
                tr_with(
                    "This month's limit of ${limit}",
                    &[("limit", &format!("{:.2}", budget.monthly_usd))],
                ),
                tr("next month"),
            ),
            _ => (
                tr_with(
                    "Today's limit of ${limit}",
                    &[("limit", &format!("{:.2}", budget.daily_usd))],
                ),
                tr("tomorrow"),
            ),
        };
        Err(tr_with(
            "{limit} is reached, so the agent waits until {when}. Open Usage to go on today anyway",
            &[("limit", &limit), ("when", &when)],
        ))
    }

    /// Whether work that nobody waits for should cost less.
    pub(super) fn must_save(&self) -> bool {
        self.settings.budget.save && self.settings.budget.is_low(&self.harness.ledger.report)
    }

    /// Writes down that a request was not made.
    pub(super) fn note_blocked(&mut self, window_id: &str, task_id: &str) {
        let usage = Usage {
            tier: Tier::Architect,
            provider: self.settings.agent.provider.clone(),
            model: self.brain_name().unwrap_or_default(),
            input_tokens: 0,
            cached_tokens: 0,
            cache_write_tokens: 0,
            output_tokens: 0,
            cost_usd: Some(0.0),
            first_token_ms: None,
            latency_ms: 0,
            status: CallStatus::BudgetBlocked,
        };
        self.note_costs(window_id, Some(task_id), vec![usage]);
    }

    /// The tokens that a request used so far, with everything that helps it. The limit counts for all
    /// of it, so that an agent can't get around it with helpers.
    pub(super) fn tokens_of(&self, id: &str) -> u64 {
        let request = self.harness.request_of(id).map_or(id, |run| run.id.as_str());
        let family = self.harness.family(request);
        let runs = self.harness.runs.iter().filter(|run| family.contains(&run.id));
        let count = |run: &Run| {
            // A program of others asks its model about the same long text again and again, as it was made to do.
            // Its provider still knows that text, so it hardly costs anything.
            let known = if run.program.is_empty() { 0 } else { run.used.cached_tokens };
            (run.used.input_tokens + run.used.output_tokens).saturating_sub(known)
        };
        runs.map(count).sum()
    }
}
