//! The pictures of files that are no text. They come after the lines, so that a file with many of them opens as fast as
//! any other, and one that nobody can read keeps no file from opening. Until then, and where there is none, the
//! name of what stands there shows.

use std::sync::Arc;

use os_core::document::objects::Object;
use os_core::document::{PictureAdder, put};
use os_core::{ChangeKind, Command, Line, OsError, PictureInText, Selection, Spot, Step, tr};
use serde_json::json;

use super::original::Original;
use super::plain;
use crate::effects::{Outcome, Request, Workspace};
use crate::jobs::JobResult;
use crate::runtime::Runtime;

/// The pixels of all pictures of a document for the screen. Whoever looks at this desktop from another computer gets
/// them too.
const FOR_SCREEN: u32 = 5_000_000;
/// The same for paper, which is sharper.
const FOR_PAPER: u32 = 24_000_000;

/// The pictures of a file as its lines came from it.
pub struct FoundPictures {
    path: String,
    file: u64,
    pictures: Vec<PictureInText>,
}

/// The bytes of a document that has some more pictures, which are in none of its lines yet.
#[derive(Debug, Clone, PartialEq)]
pub struct AddedPicture {
    /// The bytes without them, and those of the pictures. The document can have others by now.
    before: Arc<Vec<u8>>,
    pictures: Vec<Vec<u8>>,
    bytes: Vec<u8>,
    /// One for each picture.
    letters: String,
}

/// Puts one picture after the other into a file. Returns the file, and a letter for each of them.
fn add_all(
    add: &PictureAdder,
    before: &[u8],
    pictures: &[Vec<u8>],
) -> Result<(Vec<u8>, String), OsError> {
    let mut all = (before.to_vec(), String::new());
    for picture in pictures {
        let (bytes, letter) = add(&all.0, picture)?;
        all.0 = bytes;
        all.1.push(letter);
    }
    Ok(all)
}

impl Runtime {
    /// The work that puts a picture into the file of a document. [`Runtime::put_picture`] goes on with it.
    pub(crate) fn picture_to_insert(
        &self,
        request: &Request,
    ) -> Result<impl FnOnce() -> Result<Outcome, OsError> + Send + 'static, OsError> {
        let Command::InsertPicture { path, picture, more } = &request.command else {
            return Err(OsError::Invalid("this command has no picture".into()));
        };
        let document = self.documents.opened_by(&request.window_id, &plain(path))?;
        let original = document.original.as_ref();
        let found =
            original.and_then(|it| Some((it.format.add_picture.clone()?, it.bytes.clone())));
        let no_place = || OsError::File(tr("only a Word file can have pictures").into());
        let (add, before) = found.ok_or_else(no_place)?;
        document.can_change()?;
        let place = |picture: &String| {
            self.place_of(picture)
                .map(|(workspace, inside)| (workspace.clone(), inside.to_string()))
        };
        let places: Vec<_> =
            std::iter::once(picture).chain(more).map(place).collect::<Result<_, _>>()?;
        Ok(move || {
            let read =
                |(workspace, inside): &(Workspace, String)| workspace.read_whole_document(inside);
            let pictures: Vec<_> = places.iter().map(read).collect::<Result<_, _>>()?;
            let (bytes, letters) = add_all(&add, &before, &pictures)?;
            let added = AddedPicture { before, pictures, bytes, letters };
            Ok(Outcome { picture: Some(Box::new(added)), ..Outcome::default() })
        })
    }

    /// Puts the picture where the person is by now. Every other outcome stays as it is.
    pub(crate) fn put_picture(
        &mut self,
        request: &Request,
        mut outcome: Outcome,
    ) -> Result<Outcome, OsError> {
        let (Some(added), Command::InsertPicture { path, .. }) =
            (outcome.picture.take(), &request.command)
        else {
            return Ok(outcome);
        };
        let AddedPicture { before, pictures, mut bytes, mut letters } = *added;
        let (window, path) = (&request.window_id, plain(path));
        let document = self.documents.opened_by(window, &path)?;
        document.can_change()?;
        if let Some(original) =
            document.original.as_ref().filter(|it| !Arc::ptr_eq(&it.bytes, &before))
            && let Some(add) = &original.format.add_picture
        {
            // Another picture was faster, or another program.
            (bytes, letters) = add_all(add, &original.bytes, &pictures)?;
        }
        let selection = self.documents.selected_by(window, &path, &request.actor);
        let lines = document.lines();
        let end = Selection::caret(Spot { line: lines.len() - 1, letter: 0 });
        let place = |selection| put(lines, 0, selection, &letters);
        let gone = || OsError::Invalid("the document has no lines".into());
        let (step, caret) = place(selection).or_else(|| place(end)).ok_or_else(gone)?;
        if let Some(original) =
            self.documents.loaded.get_mut(&path).and_then(|it| it.original.as_mut())
        {
            original.bytes = Arc::new(bytes);
        }
        let steps = self.edit_document(&path, &request.acting_as(), &[step], None)?;
        self.go_on_at(window, &path, Selection::caret(caret));
        if let Some(original) =
            self.documents.loaded.get_mut(&path).and_then(|it| it.original.as_mut())
        {
            original.has_looked = false;
        }
        self.find_pictures(&path);
        self.save_documents();
        let file = self.documents.loaded.get(&path).and_then(|it| it.file());
        let payload = json!({ "path": path, "selection": Selection::caret(caret) });
        let change = Some(ChangeKind::Edited { path, steps, file });
        Ok(Outcome { msg_type: "picture_inserted", payload, change, ..outcome })
    }

    /// Looks for the pictures of a document in the background, once.
    pub(super) fn find_pictures(&mut self, path: &str) {
        let Some(document) = self.documents.loaded.get_mut(path) else { return };
        let has_some = !letters_in(document.lines()).is_empty();
        let Some(original) = document.original.as_mut().filter(|it| has_some && !it.has_looked)
        else {
            return;
        };
        original.has_looked = true;
        let (path, file) = (path.to_string(), original.file);
        let Some(work) = original.picture_work(FOR_SCREEN) else { return };
        self.jobs.spawn(work, move |result| {
            // Without them the document is still all there, and their names stay.
            let pictures = result.unwrap_or_else(|_| Ok(Vec::new())).unwrap_or_default();
            JobResult::PicturesFound(FoundPictures { path, file, pictures })
        });
    }

    pub(crate) fn pictures_found(&mut self, found: FoundPictures) {
        let document = self.documents.loaded.get_mut(&found.path);
        let original = document.and_then(|document| document.original.as_mut());
        // Another program can have changed the file meanwhile.
        if let Some(original) = original.filter(|original| original.file == found.file) {
            original.pictures = found.pictures;
            self.version += 1;
        }
    }
}

impl Original {
    fn picture_work(
        &self,
        most: u32,
    ) -> Option<impl FnOnce() -> Result<Vec<PictureInText>, OsError> + Send + use<>> {
        let (find, bytes) = (self.format.pictures.clone()?, self.bytes.clone());
        Some(move || find(&bytes, most))
    }

    /// The work that finds the pictures of a whole document for paper.
    pub(super) fn for_paper(
        &self,
        lines: &[Line],
    ) -> Option<impl FnOnce() -> Vec<PictureInText> + Send + use<>> {
        let letters = letters_in(lines);
        let work = self.picture_work(FOR_PAPER).filter(|_| !letters.is_empty())?;
        Some(move || {
            let mut pictures = work().unwrap_or_default();
            pictures.retain(|picture| letters.contains(&picture.letter));
            pictures
        })
    }

    /// Those of some lines. They are shared and not copied.
    pub(super) fn pictures_in(&self, lines: &[Line]) -> Vec<PictureInText> {
        if self.pictures.is_empty() {
            return Vec::new();
        }
        let letters = letters_in(lines);
        let shown = self.pictures.iter().filter(|picture| letters.contains(&picture.letter));
        shown.cloned().collect()
    }
}

/// Whether a step puts pictures or the like into a document that were not in the lines that it replaces.
pub(super) fn brings_objects(step: &Step) -> bool {
    let Step::Lines { old, new, .. } = step;
    let objects = |lines: &[Line]| -> Vec<char> {
        let letters = lines.iter().flat_map(|line| line.text.chars());
        letters.filter(|letter| Object::of(*letter).is_some()).collect()
    };
    let old = objects(old);
    objects(new).iter().any(|letter| !old.contains(letter))
}

fn letters_in(lines: &[Line]) -> Vec<char> {
    let letters = lines.iter().flat_map(|line| line.text.chars());
    letters.filter(|letter| Object::of(*letter) == Some(Object::Picture)).collect()
}
