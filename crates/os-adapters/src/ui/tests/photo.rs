//! Pictures that are as large as their space allows.

use super::*;

const RED: u32 = 0xff0000;

/// A window with one red picture and nothing else.
fn photo(w: u32, h: u32, fit: &str) -> Desktop {
    let pixels = vec![RED; (w * h) as usize];
    let photo = json!({ "type": "bitmap_box", "w": w, "h": h, "fit": fit, "pixels": pixels });
    let mut window = window("w", [0, 0, 300, 250], json!([photo]));
    if let UiNode::Window { flush, .. } = &mut window {
        *flush = true;
    }
    desktop_with(vec![window])
}

/// The width and the height of what is red.
fn red(desktop: &Desktop) -> (usize, usize) {
    let picture = Picture::new(desktop, "win95", &ViewState::default(), (W, H), 1);
    let rows: Vec<usize> = (0..H).map(|y| picture.count(Rect::new(0, y, W, 1), RED)).collect();
    (rows.iter().copied().max().unwrap_or(0), rows.iter().filter(|row| **row > 0).count())
}

#[test]
fn a_large_picture_gets_smaller_and_keeps_its_shape() {
    let (w, h) = red(&photo(800, 400, "page"));
    assert!((250..300).contains(&w), "{w}");
    assert!(w.abs_diff(h * 2) <= 2, "{w} by {h}");
}

#[test]
fn a_small_picture_stays_small_unless_it_takes_the_width() {
    assert_eq!(red(&photo(40, 20, "page")), (40, 20));
    let (w, h) = red(&photo(40, 20, "width"));
    assert!(w > 250 && w.abs_diff(h * 2) <= 2, "{w} by {h}");
}

#[test]
fn the_ground_around_a_white_page_is_not_white() {
    let mut desktop = photo(100, 200, "page");
    let UiNode::Window { children, .. } = &mut desktop.windows[0] else { panic!("not a window") };
    let UiNode::BitmapBox { pixels, .. } = &mut children[0] else { panic!("not a picture") };
    pixels.fill(0xffffff);
    let picture = Picture::new(&desktop, "shadcn", &ViewState::default(), (W, H), 1);
    assert_eq!(picture.at(150, 150), 0xffffff);
    assert_ne!(picture.at(20, 150), 0xffffff);
}

#[test]
fn a_picture_with_wrong_numbers_does_no_harm() {
    for (w, h) in [(0, 9), (u32::MAX, u32::MAX), (1, 60_000), (60_000, 1), (50, 50)] {
        for fit in ["page", "width"] {
            let mut desktop = photo(2, 2, fit);
            if let UiNode::Window { children, .. } = &mut desktop.windows[0]
                && let UiNode::BitmapBox { w: wide, h: high, .. } = &mut children[0]
            {
                (*wide, *high) = (w, h);
            }
            Picture::new(&desktop, "shadcn", &ViewState::default(), (W, H), 2);
        }
    }
}
