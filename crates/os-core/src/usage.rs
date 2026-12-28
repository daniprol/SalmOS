//! What the language models cost: one record for each call.

use serde::{Deserialize, Serialize};

/// What a brain knows about one call to a model. [`crate::Brain::take_usage`] hands it over.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Usage {
    pub tier: Tier,
    /// The `id` of the [`crate::Provider`].
    pub provider: String,
    pub model: String,
    /// All tokens that went in, also the cached ones.
    pub input_tokens: u64,
    /// The part of `input_tokens` that the provider still knew.
    pub cached_tokens: u64,
    /// The part of `input_tokens` that the provider keeps for the next time, which can cost more.
    pub cache_write_tokens: u64,
    pub output_tokens: u64,
    /// `None` when nobody knows the price, such as for a model on a server of one's
    /// own. A model on this computer costs nothing.
    pub cost_usd: Option<f64>,
    /// From the question to the first sign of an answer: a thought, a word or a tool call. `None`
    /// when there was none, or when the answer came in one piece, as from the small model.
    pub first_token_ms: Option<u64>,
    /// From the question to the end of the answer.
    pub latency_ms: u64,
    pub status: CallStatus,
}

/// Which part of the agent asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    /// Suggestions: the ideas that the person asked for, and the next steps for new letters.
    Bouncer,
    /// The large model that works on requests.
    Architect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallStatus {
    Ok,
    Error,
    /// It was not made, because it would have cost too much.
    BudgetBlocked,
}

/// A call as it is stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LlmCall {
    pub at_ms: u64,
    /// The window that it was about, or `desktop`.
    pub window_id: String,
    /// The request to the agent that it was a part of. `None` for a suggestion.
    pub task_id: Option<String>,
    #[serde(flatten)]
    pub usage: Usage,
}

/// What the calls of today and of this month used, for people. All money is an estimate.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct UsageReport {
    /// The day that is `today`, such as `2026-12-25`, where the person is.
    pub day: String,
    pub today: Period,
    pub month: Period,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Period {
    pub total: Used,
    /// In US dollars: for each hour of the day, or each day of the month.
    pub parts: Vec<f64>,
    /// By window id, the most expensive first.
    pub windows: Vec<(String, Used)>,
    /// By name, the most expensive first.
    pub models: Vec<(String, Used)>,
}

/// What some calls used together.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Used {
    pub calls: u64,
    pub cost_usd: f64,
    /// How many of the calls have no price, so that `cost_usd` is too low.
    pub unpriced: u64,
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
    /// Half of the answers came within this time, then 95 % and 99 % of them.
    pub latency_ms: [u64; 3],
}
