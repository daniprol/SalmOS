//! Uses every widget once, to find what crashes. It says nothing about whether the app does the right
//! thing: that is up to the tests.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use os_core::{Actor, Interaction, OsError, UiNode};

use super::controls::forgotten;
use super::problems::{Fits, Problems};
use super::running::{Running, Trouble};
use super::stage::Stage;
use super::widgets::{Action, actions, nodes};

/// How many steps the long walk has.
const MAX_STEPS: usize = 100;
/// After so many turns with everything on the screen, there is nothing new to find.
const MAX_TURNS: usize = 3;
/// What is typed in the second turn. Many forms take an entry only when there is a number in one of their inputs.
const NUMBER: &str = "7";
/// How often the same thing is done with rows that only differ in the argument of their id.
const MAX_ALIKE: usize = 2;
/// Goes by after each step when there are timers.
const PAUSE_MS: u64 = 1_000;
/// What happened before the first step.
pub const OPENS: &str = "When the app opens";
/// How long one step may really take.
const STEP_TIME: Duration = Duration::from_secs(3);

/// Opens a new window of the app and writes down what goes wrong.
pub fn open(
    stage: &Stage,
    app: &mut Running,
    samples: bool,
    problems: &mut Problems,
    fits: &mut Fits,
) -> bool {
    let when = if samples { OPENS } else { "When the app opens and there are no files yet" };
    let result = app.restart(stage, samples, Instant::now() + STEP_TIME);
    // The person has done nothing yet, so there is no reason for a file that can't be read.
    for trouble in &app.troubles {
        if let Trouble::Failed(_, OsError::File(_)) = trouble {
            let advice = "The person sees this as an error, so look with cmd.list_dir first";
            problems.add(when, &format!("{}. {advice}", app.words_for(trouble)));
        }
    }
    note(app, when, result, problems, fits)
}

/// Does each thing that is possible in the first view, each time in a new window. `samples` says
/// whether the practice files are there.
pub fn first_view(
    stage: &Stage,
    app: &mut Running,
    samples: bool,
    ends: Instant,
    problems: &mut Problems,
    fits: &mut Fits,
) {
    if !open(stage, app, samples, problems, fits) {
        return;
    }
    let mut alike: BTreeMap<String, usize> = BTreeMap::new();
    for action in actions(&app.view) {
        let name = action.id.split(':').next().unwrap_or_default();
        let count = alike.entry(format!("{name} {:?}", action.interaction)).or_default();
        *count += 1;
        if *count > MAX_ALIKE {
            continue;
        }
        if problems.is_full() || Instant::now() > ends {
            return;
        }
        open(stage, app, samples, problems, fits);
        let place = if samples { "first view" } else { "first view, without any files" };
        let when = format!("{} in the {place}", action.in_words());
        step(stage, app, &action, &when, problems, fits);
    }
}

/// Goes on and on in one window, so that it comes to the other screens. It always does what it did
/// least often.
pub fn long_walk(
    stage: &Stage,
    app: &mut Running,
    ends: Instant,
    problems: &mut Problems,
    fits: &mut Fits,
) {
    if !open(stage, app, true, problems, fits) {
        return;
    }
    let mut done: BTreeMap<String, usize> = BTreeMap::new();
    let mut path: Vec<String> = Vec::new();
    for _ in 0..MAX_STEPS {
        let key = |action: &Action| format!("{} {:?}", action.id, action.interaction);
        let count = |action: &Action| done.get(&key(action)).copied().unwrap_or_default();
        let Some(mut action) = actions(&app.view).into_iter().min_by_key(count) else { return };
        if count(&action) >= MAX_TURNS || problems.is_full() || Instant::now() > ends {
            return;
        }
        let turn = done.entry(key(&action)).or_default();
        *turn += 1;
        if *turn > 1
            && let Interaction::Type(text) | Interaction::Submit(text) = &mut action.interaction
        {
            *text = NUMBER.into();
        }
        let mut when = action.in_words();
        if !path.is_empty() {
            when += &format!(" after {}", path[path.len().saturating_sub(3)..].join(", "));
        }
        path.push(format!("`{}`", action.id));
        if !step(stage, app, &action, &when, problems, fits) {
            // Whatever comes next would only be about the same mistake.
            open(stage, app, true, problems, fits);
            path.clear();
        }
    }
}

/// Does it and lets a moment go by. Returns whether it worked.
fn step(
    stage: &Stage,
    app: &mut Running,
    action: &Action,
    when: &str,
    problems: &mut Problems,
    fits: &mut Fits,
) -> bool {
    app.troubles.clear();
    app.ends = Instant::now() + STEP_TIME;
    let before = app.view.clone();
    let message = action.interaction.clone().into_message(Actor::Human, stage.id, &action.id);
    let result = app
        .send(message)
        .and_then(|()| if !app.timers.is_empty() { app.wait(PAUSE_MS) } else { Ok(()) });
    if fits.wants_controls
        && let Some(problem) =
            result.is_ok().then(|| forgotten(action, &before, &app.view)).flatten()
    {
        fits.problems.add(when, &problem);
    }
    if action.interaction == Interaction::Click {
        fits.pressed(when, &before, &action.id, &app.view);
    }
    note(app, when, result, problems, fits)
}

/// Writes down what went wrong in the last step.
fn note(
    app: &mut Running,
    when: &str,
    result: Result<(), String>,
    problems: &mut Problems,
    fits: &mut Fits,
) -> bool {
    let mut has_failed = false;
    for trouble in &app.troubles {
        let words = app.words_for(trouble);
        match trouble {
            Trouble::Failed(_, OsError::Denied(_)) => problems.add(when, &words),
            // Such as reading a file that is called `text`, because that was typed. Then it is no
            // surprise that the app says so.
            Trouble::Failed(..) => has_failed = true,
            Trouble::Reported(_) if has_failed => {}
            Trouble::Reported(_) => {
                problems.add(
                    when,
                    &format!(
                        "the app shows an error with cmd.error: {words}. That is only for what the \
                         person can't change. Show words about their input in the view"
                    ),
                );
            }
        }
    }
    // Nothing crashes, but the person sees an empty page.
    for path in closed_documents(app) {
        problems.add(
            when,
            &format!(
                "the Document of `{path}` stays empty, because the app never opens it. Return \
                 cmd.open_document({path:?}) for `files_changed`, which has to be in `app.messages`"
            ),
        );
    }
    fits.look(when, std::mem::take(&mut app.views));
    if let Err(error) = &result {
        problems.add(when, error);
    }
    result.is_ok()
}

/// The documents that the app shows and never asked for.
fn closed_documents(app: &Running) -> Vec<String> {
    let shown = nodes(&app.view).into_iter().filter_map(|node| match node {
        UiNode::Document { path, .. } if !path.is_empty() => Some(path.clone()),
        _ => None,
    });
    shown.filter(|path| !app.documents.contains(path)).collect()
}
