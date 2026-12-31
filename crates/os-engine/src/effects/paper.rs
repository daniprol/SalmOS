//! PDFs, scans and photos for whoever can't look at a window. `ReadFile` gives the words of a PDF to every app and agent. An
//! agent also gets pictures: of a photo, of pages without words, and of a page that it wants to see.

use std::sync::Arc;

use os_core::{Command, OsError, Paper, PaperReader, PictureForModel, Want, tr, tr_with};
use serde_json::json;

use super::{Outcome, Request, Workspace, file_read};
use crate::apps::is_viewable;
use crate::harness::is_cut;
use crate::runtime::Runtime;

/// Reads a file: its words, and its pictures.
pub(crate) type Content =
    Box<dyn FnOnce() -> Result<(String, Vec<PictureForModel>), OsError> + Send>;

/// Whether the name says that it is a PDF or a picture that is no text. Mostly others made what is in them.
pub(crate) fn is_paper(path: &str) -> bool {
    is_viewable(path)
}

pub(crate) fn is_pdf(path: &str) -> bool {
    path.to_lowercase().ends_with(".pdf")
}

impl Runtime {
    /// Whether the text of this file comes from [`Runtime::words_of_paper`].
    pub(crate) fn has_words_of_paper(&self, path: &str) -> bool {
        is_pdf(path) && self.papers.is_some()
    }

    /// The words of a PDF, for a background thread. Fails when it has none.
    pub(crate) fn words_of_paper(
        &self,
        workspace: &Workspace,
        path: &str,
    ) -> Result<impl FnOnce() -> Result<String, OsError> + Send + use<>, OsError> {
        let (read, full) = (self.paper_reader()?, workspace.existing(path)?);
        let path = path.to_string();
        Ok(move || {
            let paper = read(&full, Want::Words)?;
            if paper.words.iter().all(String::is_empty) {
                return Err(OsError::File(tr_with(
                    "`{path}` has no words, only pictures of its pages",
                    &[("path", &path)],
                )));
            }
            Ok(in_words(&paper, false))
        })
    }

    pub(super) fn read_paper(&mut self, request: Request, path: String, lines: Option<[usize; 2]>) {
        let is_for_agent = request.ticket.is_some();
        let work = self.workspace_of(&request).and_then(|workspace| {
            Ok((
                self.words_of_paper(workspace, &path)?,
                self.paper_reader()?,
                workspace.existing(&path)?,
            ))
        });
        let (words, read, full) = match work {
            Ok(work) => work,
            Err(error) => return self.finish(request, Err(error)),
        };
        self.run_in_background(request, move || {
            if !is_for_agent {
                return Ok(file_read(&path, &words()?, lines));
            }
            // Whoever asks for some lines has seen the pictures already.
            let want = if lines.is_some() { Want::Words } else { Want::WordsOrPictures };
            let paper = read(&full, want)?;
            let content = in_words(&paper, true);
            let mut outcome = file_read(&path, &content, lines);
            outcome.payload["pages"] = json!(paper.pages);
            if lines.is_none() && is_cut(&content) {
                outcome.payload["total"] = json!(content.split('\n').count());
            }
            outcome.pictures = named(paper, &path);
            Ok(outcome)
        });
    }

    /// An agent looks at a photo, or at a page of a PDF.
    pub(super) fn look_at_paper(&mut self, request: Request, path: String, page: usize) {
        let workspace = self.workspace_of(&request);
        let work = workspace.and_then(|it| Ok((self.paper_reader()?, it.existing(&path)?)));
        let (read, full) = match work {
            Ok(work) => work,
            Err(error) => return self.finish(request, Err(error)),
        };
        self.run_in_background(request, move || {
            let paper = read(&full, Want::Page(page))?;
            let mut payload = json!({ "path": path, "shown": "the picture is with this result" });
            if paper.pages > 1 {
                (payload["page"], payload["pages"]) = (json!(page + 1), json!(paper.pages));
            }
            Ok(Outcome { payload, pictures: named(paper, &path), ..Outcome::default() })
        });
    }

    /// What is in a file, as words and pictures for a model. For a background thread.
    pub(crate) fn content_of(&self, path: &str) -> Result<Content, OsError> {
        let path = path.to_string();
        if is_paper(&path) {
            let (read, full) = (self.paper_reader()?, self.workspace.existing(&path)?);
            return Ok(Box::new(move || {
                let paper = read(&full, Want::WordsOrPictures)?;
                let pictures = named(paper.clone(), &path);
                let pictures = pictures.into_iter().map(Arc::unwrap_or_clone).collect();
                Ok((in_words(&paper, true), pictures))
            }));
        }
        if self.has_format(&path) {
            let text = self.text_of(self.workspace.clone(), &path)?;
            return Ok(Box::new(move || Ok((text()?, Vec::new()))));
        }
        let workspace = self.workspace.clone();
        Ok(Box::new(move || Ok((workspace.read(&path)?, Vec::new()))))
    }

    fn paper_reader(&self) -> Result<PaperReader, OsError> {
        let missing = || OsError::File(tr("this SalmOS can't open pictures").into());
        self.papers.clone().ok_or_else(missing)
    }
}

/// What an agent wants to read, as the command for it. A photo has no text, so to read it is to look at it.
pub(crate) fn reading(path: String, lines: Option<[usize; 2]>) -> Command {
    if is_paper(&path) && !is_pdf(&path) {
        return Command::OpenPicture { path, page: 0 };
    }
    Command::ReadFile { path, lines }
}

/// The words of all pages. A model also gets to know about the pages without any.
fn in_words(paper: &Paper, is_for_model: bool) -> String {
    let mut text = String::new();
    for (page, words) in paper.words.iter().enumerate() {
        let number = page + 1;
        if paper.pages > 1 {
            let space = if page == 0 { "" } else { "\n\n" };
            text.push_str(&format!("{space}--- page {number} of {} ---\n", paper.pages));
        }
        if !words.is_empty() || !is_for_model {
            text.push_str(words);
        } else if paper.pictures.iter().any(|(shown, _)| *shown == page) {
            text.push_str(
                "(no words that can be copied: the page is with this result, as a picture)",
            );
        } else {
            text.push_str(&format!("(no words that can be copied: use `look` with page {number})"));
        }
    }
    if paper.words.len() < paper.pages && is_for_model {
        let next = paper.words.len() + 1;
        text.push_str(&format!(
            "\n\n(The file is too long to read all of it. The pages from {next} on are not here: use `look` \
             with the number of one)"
        ));
    }
    text
}

/// The pictures with names, because a model can get several at once.
fn named(paper: Paper, path: &str) -> Vec<Arc<PictureForModel>> {
    let name = |page: usize| {
        if paper.pages > 1 { format!("{path}, page {}", page + 1) } else { path.to_string() }
    };
    let pictures = paper.pictures.into_iter();
    pictures.map(|(page, it)| Arc::new(PictureForModel { name: name(page), ..it })).collect()
}
