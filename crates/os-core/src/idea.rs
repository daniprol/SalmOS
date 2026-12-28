//! What a model suggests to do next, and how its answer is read. All brains read it here, so
//! `os-engine/src/harness/ideas_prompt.md` is right for each of them.
//!
//! A model is asked only when the person wants ideas for a window, or switched on the steps for new letters.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// What a brain should have ideas for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdeasAbout {
    /// The person waits for a few ideas for a window, or for what they selected in it.
    Window,
    /// The next step for a new letter in the mailbox. A small model is enough for that.
    Letter,
}

/// Something that the person could do next.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Idea {
    pub label: String,
    /// What the window gets when the person chooses it. With `os.ask`, the agent gets the `prompt` in the
    /// payload.
    pub msg_type: String,
    #[serde(default)]
    pub payload: Value,
}

impl Idea {
    /// Reads the answer of a model: `{ "ideas": [..] }`, best first. An error says what is wrong with it, in
    /// words for the model. A bad idea next to a good one is only left out.
    ///
    /// Some providers want every field in each answer and know no objects with free fields. So a field that
    /// is not needed can be empty, and `payload` can be the text of an object.
    pub fn read_all(answer: &Value) -> Result<Vec<Self>, String> {
        let Some(ideas) = answer["ideas"].as_array() else {
            return Err("it needs `ideas`, a list that can be empty".into());
        };
        let (good, bad): (Vec<_>, Vec<_>) = ideas.iter().map(Idea::read).partition(Result::is_ok);
        match bad.into_iter().find_map(Result::err).filter(|_| good.is_empty()) {
            Some(problem) => Err(problem),
            None => Ok(good.into_iter().flatten().collect()),
        }
    }

    fn read(idea: &Value) -> Result<Self, String> {
        let text = |name: &str| {
            let text = idea[name].as_str().unwrap_or_default().trim();
            if text.is_empty() { Err(format!("it needs `{name}`")) } else { Ok(text.to_string()) }
        };
        let (label, msg_type) = (text("label")?, text("msg_type")?);
        let payload = read_payload(&idea["payload"]);
        let payload = if msg_type == "os.ask" {
            // Models write all kinds of things into a payload that they don't need.
            let payload = payload.unwrap_or_default();
            let inside = payload["prompt"].as_str().map(str::trim).unwrap_or_default();
            json!({ "prompt": if inside.is_empty() { text("prompt")? } else { inside.into() } })
        } else {
            payload?
        };
        Ok(Idea { label, msg_type, payload })
    }

    /// The request to the agent, when it is one.
    pub fn request(&self) -> Option<&str> {
        let prompt = self.payload["prompt"].as_str().filter(|_| self.msg_type == "os.ask")?;
        Some(prompt.trim()).filter(|prompt| !prompt.is_empty())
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

/// The ideas that the person asked for last, as the agent box shows them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ideas {
    /// The window that they are about, or `desktop`.
    pub window_id: String,
    /// Whether they are about what was selected in it.
    #[serde(default)]
    pub for_selection: bool,
    pub state: IdeasState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdeasState {
    /// The model has not answered yet.
    Looking,
    /// What it suggests, best first. It may have no idea at all.
    Found(Vec<OfferedIdea>),
    /// Why there are none, in words for the person.
    Failed(String),
}

/// An [`Idea`] in the agent box.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OfferedIdea {
    pub label: String,
    /// What the agent would be asked. Empty when it is only a message to the window.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub request: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(msg_type: &str, payload: Value, prompt: &str) -> Result<Value, String> {
        let idea = json!({
            "label": " Do it ", "msg_type": msg_type, "payload": payload, "prompt": prompt,
        });
        Idea::read_all(&json!({ "ideas": [idea] })).map(|mut ideas| {
            assert_eq!((ideas.len(), ideas[0].label.as_str()), (1, "Do it"));
            ideas.remove(0).payload
        })
    }

    #[test]
    fn a_payload_is_an_object_or_the_text_of_one() {
        let milk = json!({ "value": "milk" });
        assert_eq!(payload("add", milk.clone(), ""), Ok(milk.clone()));
        assert_eq!(payload("add", json!(milk.to_string()), ""), Ok(milk));
        for nothing in [Value::Null, json!(""), json!("{}"), json!({})] {
            assert_eq!(payload("clear", nothing, ""), Ok(json!({})));
        }
        for bad in [json!("milk"), json!("[1]"), json!(["milk"]), json!(3)] {
            assert!(payload("add", bad, "").unwrap_err().contains("`payload`"));
        }
    }

    #[test]
    fn an_idea_for_the_agent_carries_its_request() {
        let asked = Ok(json!({ "prompt": "Sum it up" }));
        assert_eq!(payload("os.ask", json!(""), " Sum it up "), asked);
        assert_eq!(payload("os.ask", json!({ "prompt": "Sum it up" }), ""), asked);
        assert_eq!(payload("os.ask", json!("none"), "Sum it up"), asked, "nobody needs that one");
        for empty in [json!(""), json!({ "prompt": " " }), json!({ "text": "Sum it up" })] {
            assert!(payload("os.ask", empty, " ").unwrap_err().contains("`prompt`"));
        }
    }

    #[test]
    fn an_answer_with_a_hole_says_which_one() {
        assert_eq!(Idea::read_all(&json!({ "ideas": [] })), Ok(Vec::new()));
        for (answer, missing) in [
            (json!({}), "`ideas`"),
            (json!({ "ideas": "none" }), "`ideas`"),
            (json!({ "ideas": [{ "msg_type": "sum" }] }), "`label`"),
            (json!({ "ideas": [{ "label": "Sum" }] }), "`msg_type`"),
        ] {
            assert!(Idea::read_all(&answer).unwrap_err().contains(missing), "{missing}");
        }
        let one_is_good = json!({ "ideas": [{ "label": "?" }, { "label": "A", "msg_type": "a" }] });
        assert_eq!(Idea::read_all(&one_is_good).unwrap().len(), 1);
    }
}
