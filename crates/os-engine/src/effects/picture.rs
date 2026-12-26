//! Photos and PDFs. An adapter reads them, and that can take seconds, so it works on a background
//! thread.

use os_core::{OsError, tr};
use serde_json::json;

use super::{Outcome, Request};
use crate::runtime::Runtime;

impl Runtime {
    pub(super) fn open_picture(&mut self, request: Request, path: String, page: usize) {
        let Some(open) = self.pictures.clone() else {
            let error = OsError::File(tr("this SalmOS can't open pictures").into());
            return self.finish(request, Err(error));
        };
        let full = match self.workspace.existing(&path) {
            Ok(full) => full,
            Err(error) => return self.finish(request, Err(error)),
        };
        self.run_in_background(request, move || {
            let opened = open(&full, page)?;
            let mut payload = json!(opened);
            payload["path"] = json!(path);
            Ok(Outcome { msg_type: "picture_ready", payload, ..Outcome::default() })
        });
    }
}
