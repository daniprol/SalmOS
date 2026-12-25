use super::color::{Fill, mix};
use super::*;
use crate::ui::Themes;
use crate::ui::font::Face;

const INK: Color = Color(1);

fn picture_of(canvas: &Canvas) -> Vec<String> {
    canvas
        .pixels
        .chunks((canvas.width * canvas.scale) as usize)
        .map(|row| row.iter().map(|p| if *p == INK.0 { '#' } else { '.' }).collect())
        .collect()
}

/// A white canvas for a Smooth theme.
fn smooth_canvas(width: i32, height: i32, scale: u32) -> Canvas {
    let mut canvas = Canvas::with_scale(width, height, scale);
    canvas.begin(Themes::built_in().find("salmon"));
    canvas.pixels.fill(0xff_ffff);
    canvas
}

#[test]
fn shapes_stay_inside_the_clip_and_the_canvas() {
    let mut canvas = Canvas::new(4, 3);
    canvas.set_clip(Rect::new(1, 1, 50, 50));
    canvas.rect(Rect::new(-5, -5, 8, 50), INK);
    canvas.text(-3, -2, "outside", Face::Thin, Color(2));
    canvas.text(-3, -2, "outside", Face::Sans, Color(2));
    assert_eq!(picture_of(&canvas)[0], "....");
    canvas.set_clip(Rect::new(9, 9, 5, 5));
    canvas.rect(Rect::new(0, 0, 50, 50), Color(3));
    canvas.fill_round(Rect::new(0, 0, 50, 50), 3.0, Fill::solid(Color(3)));
    assert!(!canvas.pixels.contains(&3));
}

#[test]
fn corners_are_cut() {
    let mut canvas = Canvas::new(6, 4);
    canvas.round(Rect::new(0, 0, 6, 4), 2, INK);
    assert_eq!(picture_of(&canvas), ["..##..", ".####.", ".####.", "..##.."]);
}

#[test]
fn dither_and_dim_follow_the_same_checkerboard() {
    let mut canvas = Canvas::new(4, 2);
    canvas.dither(Rect::new(1, 0, 3, 2), Color(9), INK);
    assert_eq!(picture_of(&canvas), [".#.#", "..#."]);
    canvas.rect(Rect::new(0, 0, 4, 2), INK);
    canvas.dim(Rect::new(1, 0, 3, 2));
    assert_eq!(picture_of(&canvas), ["#.#.", "##.#"]);
}

#[test]
fn a_png_has_the_size_of_the_screen_and_an_empty_canvas_is_an_error() {
    let png = Canvas::with_scale(3, 2, 2).to_png().unwrap();
    assert_eq!(png[16..24], [0, 0, 0, 6, 0, 0, 0, 4]);
    assert!(Canvas::new(0, 0).to_png().is_err());
}

#[test]
fn half_of_two_colors_is_in_the_middle() {
    assert_eq!(mix(0x00_ff_10, 0xff_00_20, 128), 0x80_80_18);
    assert_eq!(mix(0x12_34_56, 0xff_ff_ff, 0), 0x12_34_56);
    assert_eq!(mix(0x12_34_56, 0xff_fe_fd, 256), 0xff_fe_fd);
}

#[test]
fn smooth_corners_are_symmetric_and_covered_in_part() {
    let mut canvas = smooth_canvas(20, 20, 2);
    canvas.fill_round(Rect::new(0, 0, 20, 20), 8.0, Fill::solid(Color(0)));
    let at = |x: usize, y: usize| canvas.pixels[y * 40 + x];
    assert_eq!((at(0, 0), at(20, 0), at(20, 20)), (0xff_ffff, 0, 0));
    let partly = (0..16).filter(|x| !matches!(at(*x, 4), 0 | 0xff_ffff)).count();
    assert!((1..=4).contains(&partly));
    for (x, y) in (0..20).flat_map(|x| (0..20).map(move |y| (x, y))) {
        assert_eq!((at(x, y), at(x, y)), (at(39 - x, y), at(y, x)));
    }
}

#[test]
fn a_ring_leaves_its_inside_alone() {
    let mut canvas = smooth_canvas(20, 20, 2);
    canvas.ring(Rect::new(0, 0, 20, 20), 4.0, 1.0, Color(0), 1.0);
    let row = &canvas.pixels[20 * 40..21 * 40];
    assert_eq!(row[..2], [0, 0]);
    assert!(row[2..38].iter().all(|pixel| *pixel == 0xff_ffff));
}

/// The first and last row and column with ink.
fn ink_box(canvas: &Canvas) -> (usize, usize, usize, usize) {
    let width = (canvas.width * canvas.scale) as usize;
    let inked = canvas.pixels.iter().enumerate().filter(|(_, pixel)| **pixel < 0x80_0000);
    let places: Vec<_> = inked.map(|(index, _)| (index % width, index / width)).collect();
    let (xs, ys) = (places.iter().map(|p| p.0), places.iter().map(|p| p.1));
    (xs.clone().min().unwrap(), ys.clone().min().unwrap(), xs.max().unwrap(), ys.max().unwrap())
}

#[test]
fn outline_letters_stand_on_the_baseline_at_every_scale() {
    for scale in [1, 2, 3] {
        let mut canvas = smooth_canvas(20, 20, scale);
        canvas.text(2, 5, "H", Face::Sans, Color(0));
        let (_, top, _, bottom) = ink_box(&canvas);
        assert_eq!(bottom + 1, (5 + 7) * scale as usize);
        assert!(top >= 5 * scale as usize);
    }
}
