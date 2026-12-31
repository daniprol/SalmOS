//! The clipboard of the computer, which SalmOS shares with all other programs.
//!
//! Files and pictures go the way of those that a person drops, see [`Clipboard::files`].
//!
//! A thread has it, because another program that doesn't answer can take seconds. The window waits
//! for a moment and then goes on. The thread looks at what others copy only between `watch` and
//! `rest`. On a computer without a clipboard, copy and paste work inside SalmOS only.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::Duration;

use image::ImageEncoder;
use os_core::Handed;

use crate::ui::events::{Controller, Input, Key};

/// How long a paste waits for the program that has the text.
const PATIENCE: Duration = Duration::from_millis(300);
/// The same for a picture, which can be large.
const LONG_PATIENCE: Duration = Duration::from_secs(2);
/// How often a watcher looks.
const PAUSE: Duration = Duration::from_millis(500);
/// Longer texts are cut, so that nobody can fill the memory with one paste.
const MAX_CHARS: usize = 1_000_000;

/// A handle for the clipboard. All copies of it are about the same one.
#[derive(Clone)]
pub struct Clipboard(Sender<Ask>);

enum Ask {
    Read(Sender<String>),
    /// The files on it, or else a picture that no text belongs to.
    Files(Sender<Vec<Handed>>),
    Write(String),
    WriteFiles(Vec<PathBuf>),
    Watch(Sender<String>),
    Rest,
}

type WriteFiles = Box<dyn FnMut(&[PathBuf])>;

/// What the thread needs from the system. Tests put a simple text in its place.
struct System {
    read: Box<dyn FnMut() -> Option<String>>,
    write: Box<dyn FnMut(String)>,
    files: Box<dyn FnMut() -> Vec<PathBuf>>,
    write_files: WriteFiles,
    /// The bytes of a PNG.
    picture: Box<dyn FnMut() -> Option<Vec<u8>>>,
}

impl Clipboard {
    pub(super) fn connect() -> Clipboard {
        Clipboard::start(|| {
            let board = arboard::Clipboard::new().ok()?;
            let board = std::rc::Rc::new(std::cell::RefCell::new(board));
            let (reader, files, filer, viewer) =
                (board.clone(), board.clone(), board.clone(), board.clone());
            Some(System {
                read: Box::new(move || reader.borrow_mut().get_text().ok()),
                // When it fails, the text is still in the clipboard of SalmOS.
                write: Box::new(move |text| drop(board.borrow_mut().set_text(text))),
                files: Box::new(move || files.borrow_mut().get().file_list().unwrap_or_default()),
                write_files: Box::new(move |paths| {
                    drop(filer.borrow_mut().set().file_list(paths));
                }),
                picture: Box::new(move || as_png(&viewer.borrow_mut().get_image().ok()?)),
            })
        })
    }

    fn start(open: impl FnOnce() -> Option<System> + Send + 'static) -> Clipboard {
        let (ask, asked) = channel();
        thread::spawn(move || {
            if let Some(system) = open() {
                serve(system, &asked);
            }
        });
        Clipboard(ask)
    }

    /// From now on, sends every text that is copied anywhere on this computer. What was there
    /// before is not sent.
    pub fn watch(&self) -> Receiver<String> {
        let (copied, news) = channel();
        let _ = self.0.send(Ask::Watch(copied));
        news
    }

    /// The end of [`Clipboard::watch`].
    pub fn rest(&self) {
        let _ = self.0.send(Ask::Rest);
    }

    pub fn write(&self, text: String) {
        let _ = self.0.send(Ask::Write(text));
    }

    /// Files of SalmOS, for a paste in another program.
    pub fn write_files(&self, paths: Vec<PathBuf>) {
        let _ = self.0.send(Ask::WriteFiles(paths));
    }

    /// The files that somebody copied in another program, or the picture. None when they are from SalmOS itself,
    /// because then Files knows more about them.
    pub(super) fn files(&self) -> Vec<Handed> {
        let (answer, files) = channel();
        let _ = self.0.send(Ask::Files(answer));
        files.recv_timeout(LONG_PATIENCE).unwrap_or_default()
    }

    fn read(&self) -> Option<String> {
        let (answer, text) = channel();
        self.0.send(Ask::Read(answer)).ok()?;
        text.recv_timeout(PATIENCE).ok()
    }

    /// Runs `handle`, which gives `input` to the controller. Before a paste, the controller gets
    /// what is in this clipboard, and after a copy the other way round.
    pub(super) fn around<T>(
        &self,
        input: &Input,
        controller: &mut Controller,
        handle: impl FnOnce(&mut Controller) -> T,
    ) -> T {
        if matches!(input, Input::Key { key: Key::Char('v'), mods } if mods.ctrl) {
            if let Some(text) = self.read() {
                controller.clipboard = text;
            }
            return handle(controller);
        }
        // A click in a menu copies too, so everything else may be a copy.
        let before = std::mem::take(&mut controller.clipboard);
        let result = handle(controller);
        if controller.clipboard.is_empty() {
            controller.clipboard = before;
        } else {
            let _ = self.0.send(Ask::Write(controller.clipboard.clone()));
        }
        result
    }
}

/// Answers until all handles are gone.
fn serve(system: System, asked: &Receiver<Ask>) {
    let System { read: mut text, mut write, mut files, mut write_files, mut picture } = system;
    let mut read = move || {
        let text = text()?;
        Some(text.chars().take(MAX_CHARS).collect::<String>())
    };
    let mut watcher: Option<Sender<String>> = None;
    let mut known = None;
    // The files that SalmOS put there.
    let mut own: Vec<PathBuf> = Vec::new();
    loop {
        let ask = match watcher {
            Some(_) => asked.recv_timeout(PAUSE),
            None => asked.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match ask {
            Ok(Ask::Read(answer)) => {
                if let Some(text) = read() {
                    let _ = answer.send(text);
                }
            }
            Ok(Ask::Files(answer)) => {
                let found = files();
                let found = if found.is_empty() {
                    let is_text = read().is_some_and(|text| !text.is_empty());
                    let picture = if is_text { None } else { picture() };
                    picture.into_iter().map(Handed::Picture).collect()
                } else if found.iter().map(|path| real(path)).eq(own.iter().map(|path| real(path)))
                {
                    Vec::new()
                } else {
                    found.into_iter().map(Handed::Path).collect()
                };
                let _ = answer.send(found);
            }
            Ok(Ask::Write(text)) => write(text),
            Ok(Ask::WriteFiles(paths)) => {
                write_files(&paths);
                own = paths;
            }
            Ok(Ask::Watch(copied)) => (watcher, known) = (Some(copied), read()),
            Ok(Ask::Rest) => (watcher, known) = (None, None),
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                let text = read();
                if text != known
                    && let (Some(copied), Some(text)) = (&watcher, &text)
                {
                    let _ = copied.send(text.clone());
                }
                known = text;
            }
        }
    }
}

/// Other programs can name the same file in another way.
fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn as_png(picture: &arboard::ImageData) -> Option<Vec<u8>> {
    let (width, height) = (picture.width.try_into().ok()?, picture.height.try_into().ok()?);
    let mut file = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut file);
    encoder.write_image(&picture.bytes, width, height, image::ExtendedColorType::Rgba8).ok()?;
    Some(file)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::ui::events::Mods;

    /// A clipboard with this text, and the text.
    fn clipboard(text: &str) -> (Clipboard, Arc<Mutex<String>>) {
        let text = Arc::new(Mutex::new(text.to_string()));
        let (reader, writer) = (text.clone(), text.clone());
        let clipboard = Clipboard::start(move || {
            Some(System {
                read: Box::new(move || Some(reader.lock().unwrap().clone())),
                write: Box::new(move |new| *writer.lock().unwrap() = new),
                ..no_files()
            })
        });
        (clipboard, text)
    }

    fn no_files() -> System {
        System {
            read: Box::new(|| None),
            write: Box::new(|_| {}),
            files: Box::new(Vec::new),
            write_files: Box::new(|_| {}),
            picture: Box::new(|| None),
        }
    }

    fn controller() -> Controller {
        let mut controller = Controller::default();
        controller.clipboard = "mine".into();
        controller
    }

    fn ctrl(key: char) -> Input {
        Input::Key { key: Key::Char(key), mods: Mods { ctrl: true, ..Mods::default() } }
    }

    #[test]
    fn a_paste_gets_the_text_of_other_programs() {
        let (clipboard, _) = clipboard("from outside");
        let mut controller = controller();
        clipboard.around(&ctrl('a'), &mut controller, |_| {});
        assert_eq!(controller.clipboard, "mine");
        let paste = |it: &mut Controller| assert_eq!(it.clipboard, "from outside");
        clipboard.around(&ctrl('v'), &mut controller, paste);
    }

    #[test]
    fn a_copy_goes_to_other_programs_when_something_was_selected() {
        let (clipboard, outside) = clipboard("from outside");
        let mut controller = controller();
        clipboard.around(&ctrl('c'), &mut controller, |_| {});
        assert_eq!(controller.clipboard, "mine");
        assert_eq!(clipboard.read().unwrap(), "from outside");
        clipboard.around(&ctrl('x'), &mut controller, |it| it.clipboard = "new".into());
        assert_eq!(clipboard.read().unwrap(), "new");
        // An item of a menu, with the mouse.
        let click = Input::MouseUp { x: 1, y: 1 };
        clipboard.around(&click, &mut controller, |it| it.clipboard = "newer".into());
        assert_eq!(clipboard.read().unwrap(), "newer");
        assert_eq!(*outside.lock().unwrap(), "newer");
    }

    #[test]
    fn a_watcher_hears_only_what_is_new() {
        let (clipboard, outside) = clipboard("old");
        let news = clipboard.watch();
        assert_eq!(clipboard.read().unwrap(), "old", "the watcher has started");
        *outside.lock().unwrap() = "new".into();
        assert_eq!(news.recv().unwrap(), "new");
        clipboard.rest();
        assert!(news.recv().is_err(), "nobody watches any more");
    }

    #[test]
    fn without_a_clipboard_nothing_changes() {
        let clipboard = Clipboard::start(|| None);
        let mut controller = controller();
        clipboard.around(&ctrl('v'), &mut controller, |it| assert_eq!(it.clipboard, "mine"));
    }

    #[test]
    fn files_win_over_text_and_text_over_a_picture() {
        let found = |files: &[&str], text: &str| {
            let (files, text) =
                (files.iter().map(PathBuf::from).collect::<Vec<_>>(), text.to_string());
            let clipboard = Clipboard::start(move || {
                Some(System {
                    files: Box::new(move || files.clone()),
                    read: Box::new(move || Some(text.clone())),
                    picture: Box::new(|| Some(vec![1])),
                    ..no_files()
                })
            });
            clipboard.files()
        };
        assert_eq!(found(&["/a.pdf"], "/a.pdf"), [Handed::Path("/a.pdf".into())]);
        assert_eq!(found(&[], "words"), []);
        assert_eq!(found(&[], ""), [Handed::Picture(vec![1])]);
    }

    #[test]
    fn files_from_salmos_itself_are_for_files_there() {
        let board = Arc::new(Mutex::new(vec![PathBuf::from("/other.pdf")]));
        let (reader, writer) = (board.clone(), board.clone());
        let clipboard = Clipboard::start(move || {
            Some(System {
                files: Box::new(move || reader.lock().unwrap().clone()),
                write_files: Box::new(move |paths| *writer.lock().unwrap() = paths.to_vec()),
                ..no_files()
            })
        });
        assert_eq!(clipboard.files().len(), 1);
        clipboard.write_files(vec!["/mine.pdf".into()]);
        assert_eq!(clipboard.files(), []);
        assert_eq!(*board.lock().unwrap(), [PathBuf::from("/mine.pdf")]);
        *board.lock().unwrap() = vec!["/other.pdf".into()];
        assert_eq!(clipboard.files().len(), 1, "somebody copied again in another program");
    }

    #[test]
    fn a_picture_becomes_a_png() {
        let bytes = vec![255u8; 2 * 3 * 4].into();
        let file = as_png(&arboard::ImageData { width: 2, height: 3, bytes }).unwrap();
        let picture = image::load_from_memory(&file).unwrap();
        assert_eq!((picture.width(), picture.height()), (2, 3));
    }
}
