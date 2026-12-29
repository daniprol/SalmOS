//! Tries a change of a running app, or a small new app, before the person sees it: in a copy that has the live
//! model, copies of a few files, and a folder of its own. It uses every widget once, as for a build, but
//! without tests and only for a moment, because somebody waits.

use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use os_core::{AppState, Capability, FitCheck};

use super::problems::{Fits, Problems};
use super::stage::Stage;
use super::tested::Code;
use super::useless::useless_functions;
use super::{MAX_CRASHES, MAX_MISFITS, forbidden_capability, walk};
use crate::builds::code::Files;

const WALK_TIME: Duration = Duration::from_millis(1_500);

/// What is tried.
pub struct Rehearsal {
    /// The app's name, for the errors.
    pub id: String,
    pub source: String,
    /// The app as it runs now, and the patch that it gets. `None` for a new app.
    pub change: Option<(AppState, String)>,
    /// The files in its folder, under [`crate::builds::code::SAMPLES`].
    pub files: Files,
    /// For this run alone. It is deleted at the end.
    pub folder: PathBuf,
}

/// What went wrong. An error that the app had before is not in here.
#[derive(Default)]
pub struct Tried {
    pub crashes: Vec<String>,
    /// What works, but looks wrong.
    pub misfits: Vec<String>,
}

/// Whether an app with these capabilities can be tried at all. What some of them do has no copy.
pub fn can_rehearse(capabilities: &[Capability]) -> bool {
    capabilities.iter().all(|it| forbidden_capability(it).is_none())
}

pub fn rehearse(rehearsal: &Rehearsal, fits: Option<&FitCheck>) -> Tried {
    let Rehearsal { source, change, .. } = rehearsal;
    let code = match change {
        None => Code::Lua(source.clone()),
        Some((state, patch)) => Code::Changed {
            source: source.clone(),
            state: state.clone(),
            patch: Some(patch.clone()),
        },
    };
    let mut tried = walk_through(rehearsal, code, fits);
    let has_problems = !tried.crashes.is_empty() || !tried.misfits.is_empty();
    if has_problems && let Some((state, _)) = change {
        let code = Code::Changed { source: source.clone(), state: state.clone(), patch: None };
        let before = walk_through(rehearsal, code, fits);
        tried.crashes.retain(|problem| !has_same(&before.crashes, problem));
        tried.misfits.retain(|problem| !has_same(&before.misfits, problem));
    }
    if let Some((_, patch)) = change {
        tried.crashes.extend(useless_functions(source, patch));
    }
    let _ = fs::remove_dir_all(&rehearsal.folder);
    tried
}

/// Whether this went wrong before too, maybe after other steps.
fn has_same(before: &[String], problem: &str) -> bool {
    let what = |text: &str| text.split_once(": ").map_or(text, |(_, what)| what).to_string();
    before.iter().any(|it| what(it) == what(problem))
}

fn walk_through(rehearsal: &Rehearsal, code: Code, fits: Option<&FitCheck>) -> Tried {
    let Rehearsal { id, files, folder, .. } = rehearsal;
    let stage = Stage { id, files: Rc::new(files.clone()), code, folder };
    let mut crashes = Problems::new(MAX_CRASHES);
    let mut fits = Fits::new(fits, MAX_MISFITS);
    fits.wants_controls = true;
    let ends = Instant::now() + WALK_TIME;
    match stage.load() {
        Err(error) => crashes.add("", &error),
        Ok(mut app) => {
            walk::first_view(&stage, &mut app, true, ends, &mut crashes, &mut fits);
            walk::long_walk(&stage, &mut app, ends, &mut crashes, &mut fits);
            if !app.app.app().remembers().is_empty()
                && let Err(error) = app.reopen()
            {
                crashes.add("When the window is closed and opened again", &error);
            }
        }
    }
    Tried {
        crashes: crashes.finish("errors when every widget was used once"),
        misfits: fits.problems.finish("places where something looks wrong"),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const APP: &str = "app = { title = 'Count', capabilities = { 'fs_read' } }
        function init() return { n = 0, bad = true } end
        function update(m, msg)
          if msg.type == 'add' then m.n = m.n + 1 end
          if msg.type == 'old' then error('an old mistake') end
          if msg.type == 'load' then return m, { cmd.read_file('list.txt') } end
          if msg.type == 'file_read' then m.text = msg.content end
          return m
        end
        function view(m) return Window('Count', { Text(m.n), Button { id = 'add', label = 'Add' },
          Button { id = 'old', label = 'Old' }, Button { id = 'load', label = 'Load' } }) end";

    fn tried(patch: Option<&str>, model: serde_json::Value) -> Tried {
        let folder = tempfile::tempdir().unwrap();
        let state = AppState { model, patches: Vec::new() };
        let rehearsal = Rehearsal {
            id: "count".into(),
            source: APP.into(),
            change: patch.map(|patch| (state, patch.into())),
            files: Files::from([("samples/list.txt".into(), "a b".into())]),
            folder: folder.path().join("try"),
        };
        rehearse(&rehearsal, None)
    }

    #[test]
    fn a_change_is_tried_with_the_live_model() {
        let patch = "local old = update
            function update(m, msg)
              if msg.type == 'add' and m.n == 7 then error('seven') end
              return old(m, msg)
            end";
        assert!(tried(Some(patch), json!({ "n": 0 })).crashes.is_empty());
        let crashes = tried(Some(patch), json!({ "n": 7 })).crashes;
        assert!(crashes[0].starts_with("Pressing `add`") && crashes[0].contains("seven"));
        assert_eq!(crashes.len(), 1, "the old mistake is not the fault of this change");
    }

    #[test]
    fn it_has_copies_of_files() {
        let patch = "local old = update
            function update(m, msg)
              if msg.type == 'file_read' and msg.content == 'a b' then error('has it') end
              return old(m, msg)
            end";
        assert!(tried(Some(patch), json!({ "n": 0 })).crashes[0].contains("has it"));
    }

    #[test]
    fn a_widget_keeps_what_the_person_chose() {
        let patch = |index: &str| {
            format!(
                "local old, before = view, update
                function update(m, msg)
                  if msg.type == 'kind' then m.kind = {index} return m end
                  return before(m, msg)
                end
                function view(m, default)
                  local window = old(m, default)
                  table.insert(window.children, Select {{ id = 'kind', options = {{ 'a', 'b', 'c' }},
                    selected_index = m.kind or 1 }})
                  return window
                end"
            )
        };
        let misfits =
            |index: &str| tried(Some(&patch(index)), json!({ "n": 0 })).misfits.join("\n");
        assert_eq!(misfits("msg.index"), "");
        assert!(misfits("msg.index % 3 + 1").contains("both count from 1"));
        assert!(misfits("m.kind").contains("is lost"));
    }

    #[test]
    fn tabs_show_only_the_page_that_is_open() {
        let patch = |pages: &str| {
            format!(
                "local old, before = view, update
                function update(m, msg)
                  if msg.type == 'tab' then m.tab = msg.index return m end
                  return before(m, msg)
                end
                function view(m, default)
                  local window = old(m, default)
                  table.insert(window.children, Tabs {{ id = 'tab', labels = {{ 'a', 'b' }},
                    selected_index = m.tab or 1, {pages} }})
                  return window
                end"
            )
        };
        let misfits =
            |pages: &str| tried(Some(&patch(pages)), json!({ "n": 0 })).misfits.join("\n");
        assert!(misfits("Text('one'), Text('two')").contains("all of its pages at once"));
        assert_eq!(misfits("m.tab == 2 and Text('two') or Text('one')"), "");
        assert_eq!(misfits("Text('Page'), Text(m.tab == 2 and 'two' or 'one')"), "");
    }

    #[test]
    fn a_form_is_filled_in_with_a_number_too() {
        let patch = "local old, before = view, update
            function update(m, msg)
              if msg.type == 'much' then m.much = msg.value return m end
              if msg.type == 'add' then m.entry = tonumber(m.much) return m end
              return before(m, msg)
            end
            function view(m, default)
              local window = old(m, default)
              table.insert(window.children, Input { id = 'much', value = m.much or '' })
              if m.entry then table.insert(window.children, Table { rows = { { Button { id = 'x', label = 'X' } } } }) end
              return window
            end";
        let crashes = tried(Some(patch), json!({ "n": 0 })).crashes;
        assert!(crashes[0].contains("must be text"), "{crashes:?}");
    }

    #[test]
    fn a_new_app_answers_for_all_its_mistakes() {
        assert!(tried(None, json!({})).crashes[0].contains("an old mistake"));
        assert!(!can_rehearse(&[Capability::Desktop]) && can_rehearse(&[Capability::FsRead]));
    }
}
