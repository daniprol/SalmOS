//! What a document keeps of a file that is no text: the bytes that it read, and where each line came from in them.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use os_core::{FileFormat, FileLines, Line, OsError, PictureInText, Step};

/// The number of the line is below this bit in a [`Line::origin`], and above it is a number for the bytes that
/// it came from. So a line of an older file is never taken for one of this file.
const LINE_BITS: u32 = 32;
/// Few enough that the whole number is exact in JSON everywhere.
const FILE_BITS: u32 = 20;

/// What a document keeps of a file that is no text.
pub struct Original {
    pub(super) format: FileFormat,
    /// The file as it was when its lines were read. Every save starts from here.
    pub(super) bytes: Arc<Vec<u8>>,
    pub(super) file: u64,
    pub read_only: Option<String>,
    /// The version that is being saved, and the steps that will be in the file then.
    pub(super) saving: Option<(u64, Vec<Step>)>,
    /// Why the last save was refused, and the version that it was about.
    pub refused: Option<(u64, String)>,
    /// Those that have been found so far, and whether anybody has looked for them.
    pub(super) pictures: Vec<PictureInText>,
    pub(super) has_looked: bool,
}

impl Original {
    pub(super) fn new(format: FileFormat, bytes: Vec<u8>) -> Result<(Self, Vec<Line>), OsError> {
        let FileLines { mut lines, read_only } = (format.read)(&bytes)?;
        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        let file = hasher.finish() % (1 << FILE_BITS);
        for line in &mut lines {
            line.origin = line.origin.map(|origin| origin | file << LINE_BITS);
        }
        // There is always a place for the caret.
        if lines.is_empty() {
            lines.push(Line::default());
        }
        let bytes = Arc::new(bytes);
        let original = Original {
            format,
            bytes,
            file,
            read_only,
            saving: None,
            refused: None,
            pictures: Vec::new(),
            has_looked: false,
        };
        Ok((original, lines))
    }

    pub fn is_saving(&self) -> bool {
        self.saving.is_some()
    }

    /// A step without the origins that are those of another file.
    pub fn own(&self, mut step: Step) -> Step {
        let Step::Lines { old, new, .. } = &mut step;
        for line in old.iter_mut().chain(new) {
            line.origin = line.origin.filter(|origin| origin >> LINE_BITS == self.file);
        }
        step
    }

    /// The work that makes the new bytes.
    pub(super) fn write(
        &self,
        lines: &[Line],
    ) -> impl FnOnce() -> Result<Vec<u8>, OsError> + Send + use<> {
        let (write, bytes) = (self.format.write.clone(), self.bytes.clone());
        let mut lines = lines.to_vec();
        for line in &mut lines {
            line.origin = line.origin.map(|origin| origin % (1 << LINE_BITS));
        }
        move || write(&bytes, &lines)
    }
}
