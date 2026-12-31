//! `os.fill`: the person dragged the corner of a selection, or pressed Ctrl+E. What plain code can do happens at once. For
//! the rest, a model gets the examples and the rows, see `harness/going_on/cells.rs`.

use os_core::{DocumentLook, Fill, Message, OsError, TableChange, tr, tr_with};
use serde::Deserialize;

use super::plain;
use super::table::named;
use crate::harness::{AgentPrompt, GoOn};
use crate::runtime::Runtime;

/// The payload of `os.fill`.
#[derive(Deserialize)]
struct Filling {
    id: String,
    at: String,
    from: Option<String>,
    /// Only copies the examples.
    #[serde(default)]
    copy: bool,
    /// The run whose cells these take the place of.
    instead_of: Option<String>,
}

impl Runtime {
    pub(crate) fn fill_cells(&mut self, message: &Message) -> Result<(), OsError> {
        let Filling { id, at, from, copy, instead_of } = Filling::deserialize(&message.payload)?;
        let window_id = message.window_id.clone();
        let (path, sheet, look) = self.shown_in(&window_id, &id)?;
        if look != DocumentLook::Table {
            return Err(OsError::Invalid(format!("`{id}` is no table")));
        }
        if let Some(run) = instead_of {
            self.undo_run(&run, &message.actor)?;
        }
        let whole_path = plain(&self.whole_path(&window_id, &path));
        let (at, from) = (named(&sheet, &at), from.map(|from| named(&sheet, &from)));
        let fill = Fill { id, path: whole_path, at, from };
        let document = self.document_of(&window_id, &path)?;
        let way = document.to_fill(&fill)?;
        let needs_model = !way.columns.is_empty() && !copy;
        if needs_model
            && message.actor.is_owner()
            && self.can_ask_about_file(&window_id, &fill.path)
        {
            let prompt = match &fill.from {
                Some(_) => {
                    let cells = fill.at.rsplit('!').next().unwrap_or_default();
                    tr_with("Fill {cells} like the examples", &[("cells", &cells)])
                }
                None => tr("Fill the rest of the column").into(),
            };
            let prompt = AgentPrompt {
                window_id,
                prompt,
                target: Some(fill.id.clone()),
                with_copied: true,
                by_person: true,
                goes_on: Some(GoOn::Cells(fill)),
                ..AgentPrompt::default()
            };
            self.ask_agent(prompt, false)?;
            return Ok(());
        }
        let steps = match &fill.from {
            // Without an agent, the corner does what it does everywhere.
            Some(from) => {
                let change = TableChange::Fill { at: fill.at.clone(), from: from.clone() };
                document.steps_for(&sheet, &[change])?
            }
            None if needs_model => {
                let text =
                    tr("only the agent can find out what belongs here, and it can't be asked now");
                return Err(OsError::File(text.into()));
            }
            None => document.steps_to_fill(&fill, &[])?,
        };
        let seen = document.version;
        self.submit_edit(message, path, steps, seen);
        Ok(())
    }
}
