//! The pictures of files that are no text. They come after the lines, so that a file with many of them opens as fast as
//! any other, and one that nobody can read keeps no file from opening. Until then, and where there is none, the
//! name of what stands there shows.

use os_core::document::objects::Object;
use os_core::{Line, OsError, PictureInText};

use super::formats::Original;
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

impl Runtime {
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

fn letters_in(lines: &[Line]) -> Vec<char> {
    let letters = lines.iter().flat_map(|line| line.text.chars());
    letters.filter(|letter| Object::of(*letter) == Some(Object::Picture)).collect()
}
