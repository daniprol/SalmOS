//! For SalmOS apps in Rust. An app is a normal program with three functions, as in Lua:
//!
//! ```no_run
//! use os_sdk::{About, Around, ButtonKind, Command, Message, UiNode, run, ui};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize)]
//! struct Model {
//!     count: u32,
//! }
//!
//! fn main() {
//!     run(About { title: "Counter", ..About::default() }, init, update, view);
//! }
//!
//! fn init(_: &Around) -> Model {
//!     Model { count: 0 }
//! }
//!
//! fn update(model: &mut Model, message: &Message, _: &Around) -> Vec<Command> {
//!     if message.msg_type == "add" {
//!         model.count += 1;
//!     }
//!     Vec::new()
//! }
//!
//! fn view(model: &Model, _: &Around) -> UiNode {
//!     let count = ui::heading(model.count.to_string());
//!     ui::window("Counter", vec![count, ui::button("add", "Add", ButtonKind::Primary)])
//! }
//! ```
//!
//! Build it with `cargo build --release --target wasm32-wasip1`, and SalmOS runs the `.wasm` file.
//!
//! - The widgets, messages and commands are those of `os-core`, so all that Lua apps can do works here too.
//! - Positions count from 0, and not from 1 as in Lua.
//! - Only the model stays between two calls. A `static` is new each time.
//! - `println!` would spoil the answer. Use `eprintln!`: SalmOS shows it when the program fails.
//! - A panic is shown on the window, and the model stays as it was.

pub mod ui;

use std::io::{self, Read, Write};
use std::process::exit;

use os_core::message_fields;
pub use os_core::{
    Around, ButtonKind, Capability, ChartKind, Command, FeedRow, IconName, May, Message,
    PictureFit, ProgramAsk, ProgramCall, ProgramStart, ProgramUpdate, Series, TextAlign, TextStyle,
    Tone, UiNode,
};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// What the app says about itself.
#[derive(Debug, Clone, Copy, Default)]
pub struct About<'a> {
    pub title: &'a str,
    pub icon: Option<IconName>,
    /// All that it may ever do, such as `["fs_read", "folder:trips"]`. The person sees this list before
    /// they install it.
    pub may: &'a [&'a str],
    /// Messages that it understands but no widget sends, such as `opened`, which comes when its window
    /// opens and after each start of SalmOS.
    pub messages: &'a [&'a str],
    /// What belongs into them, for agents: `&[("add", &[("value", "the text of the task")])]`.
    pub fields: &'a [(&'a str, &'a [(&'a str, &'a str)])],
    /// The fields of the model that the next window starts with.
    pub remember: &'a [&'a str],
}

/// Answers the one call that SalmOS started this program for.
///
/// The model must be a struct with named fields, so that agents can read it.
pub fn run<Model: Serialize + DeserializeOwned>(
    about: About,
    init: impl Fn(&Around) -> Model,
    update: impl Fn(&mut Model, &Message, &Around) -> Vec<Command>,
    view: impl Fn(&Model, &Around) -> UiNode,
) {
    let compute = |(): (), _: &Around| Err::<(), _>("this app computes nothing".into());
    run_and_compute(about, init, update, view, compute);
}

/// The same for an app that uses [`Command::Compute`], for work that takes longer than a message may.
///
/// `compute` gets the `input` of the command, and what it returns comes back as the message `computed`, in
/// `answer`. It runs beside the desktop, and has more time and memory than the other three. The `files` of the
/// command are ordinary files there, so `std::fs::File::open("sales/2026.csv")` and every library that reads
/// files work. An error is shown on the window, so what a person can repair belongs into the answer.
pub fn run_and_compute<Model, Input, Answer>(
    about: About,
    init: impl Fn(&Around) -> Model,
    update: impl Fn(&mut Model, &Message, &Around) -> Vec<Command>,
    view: impl Fn(&Model, &Around) -> UiNode,
    compute: impl Fn(Input, &Around) -> Result<Answer, String>,
) where
    Model: Serialize + DeserializeOwned,
    Input: DeserializeOwned,
    Answer: Serialize,
{
    let mut input = Vec::new();
    let read = io::stdin().read_to_end(&mut input).map_err(|error| error.to_string());
    let answer = read.and_then(|_| answer(&input, about, init, update, view, compute));
    let written = answer
        .and_then(|answer| io::stdout().write_all(&answer).map_err(|error| error.to_string()));
    if let Err(problem) = written {
        eprintln!("{problem}");
        exit(1);
    }
}

/// The answer to a call, both as JSON. For the tests of an app, which need no SalmOS and no WebAssembly.
pub fn answer<Model, Input, Answer>(
    call: &[u8],
    about: About,
    init: impl Fn(&Around) -> Model,
    update: impl Fn(&mut Model, &Message, &Around) -> Vec<Command>,
    view: impl Fn(&Model, &Around) -> UiNode,
    compute: impl Fn(Input, &Around) -> Result<Answer, String>,
) -> Result<Vec<u8>, String>
where
    Model: Serialize + DeserializeOwned,
    Input: DeserializeOwned,
    Answer: Serialize,
{
    let call: ProgramCall<Model> =
        serde_json::from_slice(call).map_err(|error| format!("the call from SalmOS: {error}"))?;
    let around = call.around;
    let answer = match call.ask {
        ProgramAsk::Start => serde_json::to_vec(&ProgramStart {
            title: about.title.into(),
            icon: about.icon,
            may: May::try_from(owned(about.may))?,
            messages: owned(about.messages),
            fields: message_fields(about.fields),
            remember: owned(about.remember),
            model: init(&around),
        }),
        ProgramAsk::Update { mut model, message } => {
            let commands = update(&mut model, &message, &around);
            serde_json::to_vec(&ProgramUpdate { model, commands })
        }
        ProgramAsk::View { model } => serde_json::to_vec(&view(&model, &around)),
        ProgramAsk::Compute { input } => {
            let input = serde_json::from_value(input);
            let input = input.map_err(|error| format!("the input to compute: {error}"))?;
            serde_json::to_vec(&compute(input, &around)?)
        }
    };
    answer.map_err(|error| error.to_string())
}

fn owned(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| word.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;
    use serde_json::{Value, json};

    use super::*;

    #[derive(Serialize, Deserialize)]
    struct Model {
        words: Vec<String>,
    }

    fn ask(ask: Value, may: &[&str]) -> Result<Value, String> {
        let about = About {
            title: "Words",
            may,
            messages: &["opened"],
            fields: &[("opened", &[("at", "the time")])],
            ..About::default()
        };
        let call = json!({ "ask": ask, "now_ms": 5, "utc_offset": 60, "language": "es" });
        let answer = answer(
            call.to_string().as_bytes(),
            about,
            |around| Model { words: vec![around.language.code().into()] },
            |model: &mut Model, message, _| {
                model.words.extend(message.text("value").map(String::from));
                vec![Command::ReadFile { path: "a.txt".into(), lines: None }]
            },
            |model, around| ui::window(&around.now_ms.to_string(), vec![ui::text(&model.words[0])]),
            |words: Vec<String>, _| {
                words.first().map(|word| word.len()).ok_or_else(|| "no words".into())
            },
        )?;
        Ok(serde_json::from_slice(&answer).unwrap())
    }

    #[test]
    fn a_program_answers_each_kind_of_call() {
        let start = ask(json!({ "call": "start" }), &["fs_read", "folder:trips"]).unwrap();
        assert_eq!(start["title"], "Words");
        assert_eq!(start["may"], json!(["fs_read", "folder:trips"]));
        assert_eq!(start["model"], json!({ "words": ["es"] }));

        let message = json!({ "actor": "human", "window_id": "w", "msg_type": "add",
            "payload": { "value": "sol" } });
        let model = json!({ "words": ["es"] });
        let update = ask(json!({ "call": "update", "model": model, "message": message }), &[]);
        let update = update.unwrap();
        assert_eq!(update["model"], json!({ "words": ["es", "sol"] }));
        assert_eq!(update["commands"], json!([{ "cmd": "read_file", "path": "a.txt" }]));

        let view = ask(json!({ "call": "view", "model": { "words": ["sol"] } }), &[]).unwrap();
        assert_eq!((&view["type"], &view["title"]), (&json!("window"), &json!("5")));
        assert_eq!(view["children"][0]["content"], "sol");

        let compute = |input| ask(json!({ "call": "compute", "input": input }), &[]);
        assert_eq!(compute(json!(["luna"])).unwrap(), 4);
        assert_eq!(compute(json!([])).unwrap_err(), "no words");
        assert!(compute(json!(5)).unwrap_err().contains("the input to compute"));
    }

    #[test]
    fn a_mistake_says_what_is_wrong() {
        assert!(ask(json!({ "call": "start" }), &["fs_raed"]).unwrap_err().contains("fs_raed"));
        let wrong = ask(json!({ "call": "view", "model": {} }), &[]).unwrap_err();
        assert!(wrong.contains("missing field `words`"), "{wrong}");
    }
}
