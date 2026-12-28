//! A document as a file of another kind, beside the one that it is.

use os_core::document::lists::numbers_of;
use os_core::{Command, OsError, Seen, tr};
use serde_json::json;

use super::{in_copy, plain};
use crate::effects::{Outcome, Request};
use crate::runtime::Runtime;

impl Runtime {
    /// The work that makes the file, for another thread. The text is as it is now.
    pub(crate) fn export(
        &self,
        request: &Request,
    ) -> Result<impl FnOnce() -> Result<Outcome, OsError> + Send + 'static, OsError> {
        let Command::ExportDocument { path, new_path } = &request.command else {
            return Err(OsError::Invalid("this command makes no file".into()));
        };
        let (path, new_path) = (plain(path), plain(new_path));
        let document = self.documents.opened_by(&request.window_id, &path)?;
        if !document.problem.is_empty() {
            return Err(OsError::File(document.problem.clone()));
        }
        if !new_path.to_lowercase().ends_with(".pdf") || in_copy(&new_path).is_some() {
            return Err(OsError::File(tr("a document can only become a PDF").into()));
        }
        let print = self.printer.clone();
        let print = print.ok_or_else(|| OsError::File(tr("this SalmOS can't make PDFs").into()))?;
        let lines = document.lines().to_vec();
        let (kinds, colors) = document.page(0..lines.len()).unwrap_or_default();
        let is_rich = document.is_rich();
        let numbers = if is_rich { numbers_of(&lines) } else { Vec::new() };
        let pictures = document.original.as_ref().and_then(|it| it.for_paper(&lines));
        let total = lines.len();
        let mut seen = Seen { lines, kinds, colors, total, is_rich, numbers, ..Seen::default() };
        let workspace = self.workspace.clone();
        Ok(move || {
            seen.pictures = pictures.map(|find| find()).unwrap_or_default();
            let made_folder = workspace.missing_folder(&new_path);
            let (new_path, change) = workspace.make_file(&new_path, &print(&seen)?)?;
            Ok(Outcome {
                msg_type: "document_exported",
                payload: json!({ "path": path, "new_path": new_path }),
                files_changed: true,
                change: Some(change),
                made_folder,
                ..Outcome::default()
            })
        })
    }
}
