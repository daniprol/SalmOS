//! What a call costs, by the public price lists of the providers.
//!
//! This is an estimate. The bill of the provider decides: a discount, a tax or a new price is not
//! in here. The sources:
//!
//! - <https://platform.claude.com/docs/en/about-claude/pricing>
//! - <https://developers.openai.com/api/docs/pricing>
//! - <https://ai.google.dev/gemini-api/docs/pricing>

use super::provider::{Provider, Tokens};

/// When somebody last compared this list with the sources.
pub const PRICES_CHECKED: &str = "2026-12-25";

/// US dollars for a million tokens.
#[derive(Clone, Copy)]
struct Price {
    model: &'static str,
    input: f64,
    cached: f64,
    cache_write: f64,
    output: f64,
    /// A request with a longer input than this costs more, all of it.
    long: Option<Long>,
}

#[derive(Clone, Copy)]
struct Long {
    /// The largest input at the normal price.
    over: u64,
    input_times: f64,
    output_times: f64,
}

const fn price(
    model: &'static str,
    input: f64,
    cached: f64,
    cache_write: f64,
    output: f64,
) -> Price {
    Price { model, input, cached, cache_write, output, long: None }
}

const fn long(price: Price, over: u64, input_times: f64, output_times: f64) -> Price {
    Price { long: Some(Long { over, input_times, output_times }), ..price }
}

/// All current models of OpenAI cost more above this input.
const fn openai(model: &'static str, input: f64, cached: f64, output: f64) -> Price {
    long(price(model, input, cached, input * 1.25, output), 272_000, 2.0, 1.5)
}

const ANTHROPIC: [Price; 13] = [
    price("claude-fable-5-2", 8.0, 0.2, 10.0, 40.0),
    price("claude-fable-5-1", 10.0, 0.25, 12.5, 50.0),
    price("claude-opus-5-6", 4.0, 0.2, 5.0, 20.0),
    price("claude-opus-5-5", 4.0, 0.2, 5.0, 20.0),
    price("claude-opus-5", 5.0, 0.5, 6.25, 25.0),
    price("claude-opus-4-8", 5.0, 0.5, 6.25, 25.0),
    price("claude-opus-4-7", 5.0, 0.5, 6.25, 25.0),
    price("claude-sonnet-5-6", 2.0, 0.1, 2.5, 10.0),
    price("claude-sonnet-5-5", 2.0, 0.1, 2.5, 10.0),
    price("claude-sonnet-5", 2.0, 0.2, 2.5, 10.0),
    price("claude-sonnet-4-6", 3.0, 0.3, 3.75, 15.0),
    long(price("claude-haiku-5-5", 0.1, 0.01, 0.125, 0.5), 100_000, 5.0, 5.0),
    price("claude-haiku-4-5", 1.0, 0.1, 1.25, 5.0),
];

const OPENAI: [Price; 9] = [
    openai("gpt-6.3-astra", 8.0, 0.4, 40.0),
    openai("gpt-6.2-astra", 8.0, 0.4, 40.0),
    openai("gpt-6-astra", 10.0, 1.0, 50.0),
    openai("gpt-6.2-sol", 2.0, 0.1, 10.0),
    openai("gpt-6.1-sol", 2.0, 0.1, 10.0),
    openai("gpt-6-sol", 2.0, 0.2, 10.0),
    openai("gpt-6.1-terra", 1.0, 0.05, 5.0),
    openai("gpt-6-luna", 0.1, 0.01, 0.5),
    price("gpt-5.4-nano", 0.2, 0.02, 0.2, 1.25),
];

/// The two 3.x Flash models are at half this price until the end of 2026.
const GEMINI: [Price; 7] = [
    price("gemini-4-carbon", 4.0, 0.2, 5.0, 20.0),
    price("gemini-4-neon", 3.0, 0.15, 3.75, 15.0),
    price("gemini-4-hydrogen", 1.5, 0.075, 1.875, 7.5),
    price("gemini-helium", 1.5, 0.075, 1.5, 7.5),
    price("gemini-3.8-flash", 1.5, 0.15, 1.5, 7.5),
    price("gemini-3.6-flash", 1.5, 0.15, 1.5, 7.5),
    price("gemini-3.5-flash-lite", 0.3, 0.03, 0.3, 2.5),
];

/// The estimated cost in US dollars. `None` when nobody here knows the price.
pub(crate) fn estimate(provider: Provider, tokens: &Tokens) -> Option<f64> {
    let prices: &[Price] = match provider {
        Provider::Anthropic => &ANTHROPIC,
        Provider::OpenAi => &OPENAI,
        Provider::Gemini => &GEMINI,
        Provider::OwnServer => &[],
    };
    let price = prices.iter().find(|price| is_model(&tokens.model, price.model))?;
    let (input_times, output_times) = match price.long {
        Some(long) if tokens.input > long.over => (long.input_times, long.output_times),
        _ => (1.0, 1.0),
    };
    let fresh = tokens.input.saturating_sub(tokens.cached + tokens.cache_write);
    let input = fresh as f64 * price.input
        + tokens.cached as f64 * price.cached
        + tokens.cache_write as f64 * price.cache_write;
    let output = tokens.output as f64 * price.output;
    Some((input * input_times + output * output_times) / 1_000_000.0)
}

/// Some providers answer with the full name of a version, such as `claude-haiku-4-5-20251001`.
fn is_model(full_name: &str, known: &str) -> bool {
    full_name.strip_prefix(known).is_some_and(|rest| rest.is_empty() || rest.starts_with("-20"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cost(provider: Provider, model: &str, numbers: [u64; 4]) -> Option<f64> {
        let [input, cached, cache_write, output] = numbers;
        let tokens = Tokens { model: model.into(), input, cached, cache_write, output };
        estimate(provider, &tokens).map(|cost| (cost * 1e6).round() / 1e6)
    }

    #[test]
    fn the_example_of_anthropic_comes_out_right() {
        let opus = |numbers| cost(Provider::Anthropic, "claude-opus-5-6", numbers);
        assert_eq!(opus([50_000, 0, 0, 15_000]), Some(0.5));
        assert_eq!(opus([50_000, 40_000, 0, 15_000]), Some(0.348));
        assert_eq!(opus([50_000, 0, 40_000, 0]), Some(0.24));
    }

    #[test]
    fn a_long_input_costs_more() {
        let haiku = |input| cost(Provider::Anthropic, "claude-haiku-5-5", [input, 0, 0, 1000]);
        assert_eq!(haiku(100_000), Some(0.0105));
        assert_eq!(haiku(200_000), Some(0.1025));
        assert_eq!(cost(Provider::OpenAi, "gpt-6.2-sol", [300_000, 0, 0, 1000]), Some(1.215));
    }

    #[test]
    fn versions_have_the_price_of_their_model_and_others_have_none() {
        let one = [1_000_000, 0, 0, 0];
        assert_eq!(cost(Provider::Anthropic, "claude-haiku-4-5-20251001", one), Some(1.0));
        assert_eq!(cost(Provider::Anthropic, "claude-opus-5-20260701", one), Some(5.0));
        assert_eq!(cost(Provider::Anthropic, "claude-opus-5-9", one), None);
        assert_eq!(cost(Provider::OwnServer, "qwen3", one), None);
    }

    #[test]
    fn every_model_that_people_can_choose_has_a_price() {
        for provider in Provider::ALL {
            let defaults = provider.default_models().map(|(large, small)| [large, small]);
            for model in provider.models().iter().chain(defaults.iter().flatten()) {
                assert!(cost(provider, model, [1, 0, 0, 1]).is_some(), "{model}");
            }
        }
    }
}
