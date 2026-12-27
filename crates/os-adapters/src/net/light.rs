//! What a viewer gets has to fit into one packet, see `MAX_PACKET_BYTES` in [`super::client`]. One document is never too
//! large for it, but several with many pictures could be.

use os_core::{Desktop, UiNode};

/// The most pixels of pictures in documents, each of which is six bytes on the way.
const MOST_PIXELS: usize = 7_500_000;

/// The documents in front keep their pictures, and those that are too much show the names of theirs.
pub fn light(mut desktop: Desktop) -> Desktop {
    let mut pixels = 0;
    for window in desktop.windows.iter_mut().rev() {
        window.each(&mut |node| {
            let UiNode::Document { seen: Some(seen), .. } = node else { return };
            let here: usize = seen.pictures.iter().map(|it| it.picture.pixels.len()).sum();
            match pixels + here > MOST_PIXELS {
                true => seen.pictures.clear(),
                false => pixels += here,
            }
        });
    }
    desktop
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use os_core::{Picture, PictureInText, Seen};
    use serde_json::json;

    use super::*;

    #[test]
    fn the_document_in_front_keeps_its_pictures() {
        let picture = Arc::new(Picture { w: 2000, h: 2000, pixels: vec![0; 4_000_000] });
        let window = || {
            let picture = picture.clone();
            let picture = PictureInText {
                letter: 'a',
                w: 9,
                h: 9,
                is_alone: false,
                is_photo: false,
                picture,
            };
            let seen = Seen { pictures: vec![picture], ..Seen::default() };
            let mut node =
                serde_json::from_value(json!({ "type": "document", "id": "a", "path": "" }));
            if let Ok(UiNode::Document { seen: it, .. }) = &mut node {
                *it = Some(Box::new(seen));
            }
            node.unwrap()
        };
        let desktop = Desktop { windows: vec![window(), window()], ..Desktop::default() };
        let count = |node: &UiNode| match node {
            UiNode::Document { seen: Some(seen), .. } => seen.pictures.len(),
            _ => 9,
        };
        assert_eq!(light(desktop).windows.iter().map(count).collect::<Vec<_>>(), [0, 1]);
    }
}
