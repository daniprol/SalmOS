//! Tier 2, intuition: what a small, fast model says about an event, and how its answer is read. All brains
//! read it here, so `os-engine/src/harness/bouncer_prompt.md` is right for each of them.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "decision", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BouncerDecision {
    Ignore,
    /// Offers the person a dotted button. Pressing it sends `msg_type` to the window.
    ShowGhostHint {
        label: String,
        msg_type: String,
        #[serde(default)]
        payload: Value,
    },
    /// Hands the event to the large model with this prompt.
    WakeLlm {
        prompt: String,
    },
}

impl BouncerDecision {
    /// Reads the answer of a model. An error says what is wrong with it, in words for the model.
    ///
    /// Some providers want every field in each answer and know no objects with free fields. So a field that
    /// is not needed can be empty, and `payload` can be the text of an object.
    pub fn read(answer: &Value) -> Result<Self, String> {
        let text = |name: &str| {
            let text = answer[name].as_str().unwrap_or_default().trim();
            if text.is_empty() { Err(format!("it needs `{name}`")) } else { Ok(text.to_string()) }
        };
        match answer["decision"].as_str().unwrap_or_default() {
            "IGNORE" => Ok(BouncerDecision::Ignore),
            "WAKE_LLM" => Ok(BouncerDecision::WakeLlm { prompt: text("prompt")? }),
            "SHOW_GHOST_HINT" => {
                let (label, msg_type) = (text("label")?, text("msg_type")?);
                let mut payload = read_payload(&answer["payload"])?;
                if msg_type == "os.ask" {
                    let inside = payload["prompt"].as_str().map(str::trim).unwrap_or_default();
                    let prompt = if inside.is_empty() { text("prompt")? } else { inside.into() };
                    payload = json!({ "prompt": prompt });
                }
                Ok(BouncerDecision::ShowGhostHint { label, msg_type, payload })
            }
            _ => Err("`decision` must be IGNORE, SHOW_GHOST_HINT or WAKE_LLM".into()),
        }
    }
}

fn read_payload(payload: &Value) -> Result<Value, String> {
    let payload = match payload {
        Value::Null => json!({}),
        Value::String(text) if text.trim().is_empty() => json!({}),
        Value::String(text) => serde_json::from_str(text).unwrap_or_default(),
        other => other.clone(),
    };
    if payload.is_object() { Ok(payload) } else { Err("`payload` must be an object".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hint(msg_type: &str, payload: Value, prompt: &str) -> Result<Value, String> {
        let answer = json!({
            "decision": "SHOW_GHOST_HINT", "label": " Do it ", "msg_type": msg_type,
            "payload": payload, "prompt": prompt,
        });
        BouncerDecision::read(&answer).map(|decision| match decision {
            BouncerDecision::ShowGhostHint { label, payload, .. } if label == "Do it" => payload,
            other => panic!("{other:?}"),
        })
    }

    #[test]
    fn a_payload_is_an_object_or_the_text_of_one() {
        let milk = json!({ "value": "milk" });
        assert_eq!(hint("add", milk.clone(), ""), Ok(milk.clone()));
        assert_eq!(hint("add", json!(milk.to_string()), ""), Ok(milk));
        for nothing in [Value::Null, json!(""), json!("{}"), json!({})] {
            assert_eq!(hint("clear", nothing, ""), Ok(json!({})));
        }
        for bad in [json!("milk"), json!("[1]"), json!(["milk"]), json!(3)] {
            assert!(hint("add", bad, "").unwrap_err().contains("`payload`"));
        }
    }

    #[test]
    fn a_hint_for_the_agent_carries_its_request() {
        let asked = Ok(json!({ "prompt": "Sum it up" }));
        assert_eq!(hint("os.ask", json!(""), " Sum it up "), asked);
        assert_eq!(hint("os.ask", json!({ "prompt": "Sum it up" }), ""), asked);
        for payload in [json!(""), json!({ "prompt": " " }), json!({ "text": "Sum it up" })] {
            assert!(hint("os.ask", payload, " ").unwrap_err().contains("`prompt`"));
        }
    }

    #[test]
    fn an_answer_with_a_hole_says_which_one() {
        let read = |answer: Value| BouncerDecision::read(&answer);
        assert_eq!(read(json!({ "decision": "IGNORE", "label": "" })), Ok(BouncerDecision::Ignore));
        for (answer, missing) in [
            (json!({}), "`decision`"),
            (json!({ "decision": "WAKE_LLM", "prompt": "" }), "`prompt`"),
            (json!({ "decision": "SHOW_GHOST_HINT", "msg_type": "sum" }), "`label`"),
            (json!({ "decision": "SHOW_GHOST_HINT", "label": "Sum" }), "`msg_type`"),
        ] {
            assert!(read(answer).unwrap_err().contains(missing), "{missing}");
        }
    }
}
