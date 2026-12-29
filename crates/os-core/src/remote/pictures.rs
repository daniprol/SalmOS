//! Large pictures on their way to a viewer. They go in packets of their own, once each. In the desktop, a picture has its
//! name in place of the pixels: two numbers, which are too few for its size.

use std::collections::HashMap;
use std::sync::Arc;

use crate::error::OsError;
use crate::picture::Picture;
use crate::ui::{Desktop, UiNode};

/// Smaller pictures, such as those that an app draws itself, stay in the desktop.
const LARGE: u64 = 4096;
/// How many pixels can wait for the change that needs them. A host that sends more does something wrong.
const MOST_WAITING: usize = 64 * 1024 * 1024;

/// The first bytes of the SHA-256 of a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PictureName(pub [u32; 2]);

impl PictureName {
    /// What stands in the desktop for a picture of this size.
    pub fn in_place_of(self, picture: &Picture) -> Arc<Picture> {
        Arc::new(Picture { w: picture.w, h: picture.h, pixels: self.0.to_vec() })
    }

    fn of(picture: &Picture) -> Option<Self> {
        let name = picture.pixels.as_slice().try_into().ok()?;
        is_large(picture).then_some(PictureName(name))
    }
}

fn is_large(picture: &Picture) -> bool {
    u64::from(picture.w) * u64::from(picture.h) > LARGE
}

/// Puts something else in the place of every large picture of a desktop.
pub fn replace_pictures(
    desktop: &mut Desktop,
    mut other: impl FnMut(Arc<Picture>) -> Arc<Picture>,
) {
    for window in &mut desktop.windows {
        window.each(&mut |node| match node {
            UiNode::BitmapBox { w, h, pixels, .. } => {
                let picture = Picture { w: *w, h: *h, pixels: std::mem::take(pixels) };
                let picture = Arc::new(picture);
                let picture = if is_large(&picture) { other(picture) } else { picture };
                *pixels = Arc::unwrap_or_clone(picture).pixels;
            }
            UiNode::Document { seen: Some(seen), .. } => {
                for it in seen.pictures.iter_mut().filter(|it| is_large(&it.picture)) {
                    it.picture = other(it.picture.clone());
                }
            }
            _ => {}
        });
    }
}

/// The pictures that a viewer has.
#[derive(Default)]
pub(super) struct Pictures {
    kept: HashMap<PictureName, Arc<Picture>>,
    /// Those that came after the last change. The next one can need them.
    waiting: Vec<PictureName>,
}

impl Pictures {
    pub fn add(&mut self, name: PictureName, picture: Arc<Picture>) -> Result<(), OsError> {
        self.kept.insert(name, picture);
        self.waiting.push(name);
        let waiting = self.waiting.iter().filter_map(|name| self.kept.get(name));
        if waiting.map(|it| it.pixels.len()).sum::<usize>() > MOST_WAITING {
            return Err(OsError::Network("the host sent too many pictures".into()));
        }
        Ok(())
    }

    /// What came until now belongs to the change that has just arrived.
    pub fn arrived(&mut self) {
        self.waiting.clear();
    }

    /// Puts the pictures into the desktop, and forgets those that it doesn't need any more.
    pub fn fill(&mut self, desktop: &mut Desktop) {
        let mut used = HashMap::new();
        replace_pictures(desktop, |place| {
            let found =
                PictureName::of(&place).and_then(|name| Some((name, self.kept.get(&name)?)));
            let Some((name, picture)) = found.filter(|(_, it)| (it.w, it.h) == (place.w, place.h))
            else {
                return place;
            };
            used.insert(name, picture.clone());
            picture.clone()
        });
        for name in &self.waiting {
            if let Some(picture) = self.kept.get(name) {
                used.insert(*name, picture.clone());
            }
        }
        self.kept = used;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::PictureFit;

    fn desktop(pixels: Vec<u32>) -> Desktop {
        let picture =
            UiNode::BitmapBox { w: 100, h: 50, pixels, fit: PictureFit::None, id: String::new() };
        Desktop { windows: vec![UiNode::window("Photo", vec![picture])], ..Desktop::default() }
    }

    #[test]
    fn a_picture_finds_its_place_and_goes_when_nothing_shows_it() {
        let picture = Arc::new(Picture { w: 100, h: 50, pixels: vec![7; 5000] });
        let (name, next) = (PictureName([1, 2]), PictureName([3, 4]));
        let mut pictures = Pictures::default();
        pictures.add(name, picture.clone()).unwrap();
        let mut shown = desktop(name.0.to_vec());
        pictures.arrived();
        pictures.add(next, picture).unwrap();
        pictures.fill(&mut shown);
        assert_eq!(shown, desktop(vec![7; 5000]));

        // The next one hasn't been shown yet, so it stays.
        pictures.fill(&mut desktop(vec![]));
        assert_eq!(pictures.kept.keys().collect::<Vec<_>>(), [&next]);
        pictures.arrived();
        let mut unknown = desktop(name.0.to_vec());
        pictures.fill(&mut unknown);
        assert_eq!(unknown, desktop(name.0.to_vec()));
        assert!(pictures.kept.is_empty());
    }

    #[test]
    fn a_host_can_not_fill_the_memory() {
        let mut pictures = Pictures::default();
        let picture = Arc::new(Picture { w: 4000, h: 4000, pixels: vec![0; 16_000_000] });
        let results = (0..5).map(|n| pictures.add(PictureName([n, 0]), picture.clone()));
        assert_eq!(results.filter(Result::is_err).count(), 1);
    }
}
