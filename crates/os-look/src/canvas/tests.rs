//! A picture that was changed in parts has to be the same as one that was drawn at once.

use std::sync::Arc;

use vello_cpu::Pixmap;

use super::*;
use crate::skin::{BLACK, Fill, Shadow, Skin, WHITE, hex, two};
use crate::text::{Face, font};

/// The two canvases round a blur a little differently.
const SAME: u8 = 1;

fn draw_ground(c: &mut Canvas) {
    let sheet = rect(0., 0., c.w, c.h);
    c.rect(sheet, WHITE);
}

/// How far apart two pictures are at most.
fn difference(a: &Canvas, b: &Canvas) -> u8 {
    let pairs = a.pix.data_as_u8_slice().iter().zip(b.pix.data_as_u8_slice());
    pairs.map(|(a, b)| a.abs_diff(*b)).max().unwrap_or_default()
}

/// Draws these one after the other on the same canvas, and each on a new one too.
fn check(scale: f32, pictures: &[&dyn Fn(&mut Canvas)]) -> Canvas {
    let mut kept = Canvas::new(200., 150., scale);
    for (index, picture) in pictures.iter().enumerate() {
        let draw = |c: &mut Canvas| {
            draw_ground(c);
            picture(c);
        };
        kept.draw_changes(draw);
        let mut fresh = Canvas::new(200., 150., scale);
        fresh.begin();
        draw(&mut fresh);
        fresh.finish();
        let difference = difference(&kept, &fresh);
        assert!(difference <= SAME, "picture {index} at {scale}: {difference}");
    }
    kept
}

fn changed(c: &Canvas) -> Vec<[usize; 4]> {
    c.changed_parts().collect()
}

#[test]
fn only_what_is_new_or_gone_is_drawn_again() {
    let mut c = Canvas::new(300., 300., 1.);
    let mut draw = |boxes: &[(f32, f32)]| {
        c.draw_changes(|c| {
            draw_ground(c);
            boxes.iter().for_each(|(x, y)| c.rect(rect(*x, *y, 10., 10.), BLACK));
        });
        changed(&c)
    };
    assert_eq!(draw(&[(0., 0.)]), [[0, 0, 300, 300]]);
    assert!(draw(&[(0., 0.)]).is_empty());
    assert_eq!(draw(&[(0., 0.), (80., 80.)]), [[80, 80, 90, 90]]);
    assert_eq!(draw(&[(80., 80.)]), [[0, 0, 10, 10]]);
    assert_eq!(draw(&[(295., -5.)]).len(), 2, "what is outside of the sheet doesn't count");
}

#[test]
fn the_order_counts() {
    let (red, blue) = (hex(0xff0000), hex(0x0000ff));
    let red = |c: &mut Canvas| c.rect(rect(10., 10., 60., 60.), red);
    let blue = |c: &mut Canvas| c.rect(rect(40., 40., 60., 60.), blue);
    let c = check(1., &[&|c| (red(c), blue(c)).0, &|c| (blue(c), red(c)).0]);
    assert!(!changed(&c).is_empty());
}

#[test]
fn what_is_cut_off_can_still_change_how_the_rest_looks() {
    let fill = two(hex(0xff0000), hex(0x0000ff));
    let skin = Skin { fill, ..Skin::default() };
    // The clip hides both ends, so only the colors between them move.
    let picture = |y: f32, radius: f32| {
        let skin = &skin;
        move |c: &mut Canvas| {
            c.clip(rect(20., 40., 100., 50.), [radius; 4]);
            c.skin(rect(0., y, 200., 200.), skin);
            c.unclip();
        }
    };
    check(1.25, &[&picture(-20., 0.), &picture(-40., 0.), &picture(-40., 12.)]);
}

#[test]
fn layers_and_sharp_edges_are_a_part_of_the_look() {
    let wheel = |c: &mut Canvas| c.glow(90., 70., 50., hex(0x30a080), WHITE.alpha(0));
    let line = |c: &mut Canvas| {
        let mut path = BezPath::new();
        path.move_to((10., 10.));
        path.quad_to((90., 20.), (150., 130.));
        c.stroke(&path, 0., 0., 1., 3., BLACK);
    };
    let faded = |opacity: f32| {
        move |c: &mut Canvas| {
            c.fade(opacity);
            wheel(c);
            line(c);
            c.unfade();
        }
    };
    let sharp = |c: &mut Canvas| {
        c.sharp(true);
        line(c);
        c.sharp(false);
    };
    check(1.5, &[&line, &sharp, &faded(0.5), &faded(0.9), &line]);
}

#[test]
fn letters_shadows_and_patterns_come_and_go() {
    let shadow = |inset, blur, y| Shadow { x: 0., y, blur, spread: 2., color: BLACK, inset };
    let shadows = vec![shadow(false, 12., 4.), shadow(false, 0., 2.), shadow(true, 5., 1.)];
    let dots = Fill::Dots { paper: WHITE, ink: BLACK, step: 6., size: 3. };
    let lines = Fill::Lines { paper: WHITE, ink: hex(0x808080), step: 4., width: 1. };
    let card = |fill: &Fill, x: f32, words: &'static str| {
        let border = (1., BLACK.into());
        let skin = Skin { fill: fill.clone(), radius: [8.; 4], border, ..Skin::default() };
        let skin = Skin { shadows: shadows.clone(), ..skin };
        move |c: &mut Canvas| {
            c.skin(rect(x, 30., 90., 70.), &skin);
            c.text(x + 8., 60., words, font(Face::Inter, 15.), hex(0x204060));
            c.dashed(rect(x - 4., 26., 98., 78.), 6., 2., [6., 4.], BLACK);
        }
    };
    for scale in [1., 1.25, 2.] {
        let plain = WHITE.into();
        let pictures: [&dyn Fn(&mut Canvas); 5] = [
            &card(&plain, 40., "Ágil jÿ"),
            &card(&plain, 40., "Ágil jÿ 😀"),
            &card(&plain, 47., "Ágil"),
            &card(&dots, 47., "Ágil"),
            &card(&lines, 60., "鮭 Ágil"),
        ];
        check(scale, &pictures);
    }
}

#[test]
fn many_small_parts_become_one() {
    let row = |count: usize, color: Rgba| {
        move |c: &mut Canvas| {
            (0..count).for_each(|at| c.rect(rect(at as f32 * 20., at as f32 * 15., 3., 3.), color));
        }
    };
    let parts = |count| changed(&check(4., &[&row(count, BLACK), &row(count, hex(0x808080))]));
    assert_eq!(parts(8).len(), 8);
    assert_eq!(parts(9), [[0, 0, 652, 492]]);
}

#[test]
fn another_picture_at_the_same_place_is_new() {
    let mut c = Canvas::new(20., 20., 1.);
    let mut picture = Arc::new(Pixmap::new(20, 20));
    for shade in 0..50 {
        // The old one is gone here, so the new one could be at the same place in memory.
        drop(std::mem::replace(&mut picture, Arc::new(Pixmap::new(1, 1))));
        let mut new = Pixmap::new(20, 20);
        new.data_as_u8_slice_mut().fill(255 - shade);
        picture = Arc::new(new);
        c.draw_changes(|c| {
            c.rect(rect(0., 0., 20., 20.), BLACK);
            c.stamp(rect(0., 0., 20., 20.), &picture, false);
        });
        assert_eq!(c.pix.data_as_u8_slice()[0], 255 - shade);
        c.draw_changes(|c| {
            c.rect(rect(0., 0., 20., 20.), BLACK);
            c.stamp(rect(0., 0., 20., 20.), &picture, false);
        });
        assert!(changed(&c).is_empty());
    }
}

#[test]
fn kept_shadows_need_no_more_room_than_the_sheet() {
    let mut c = Canvas::new(200., 150., 1.);
    for width in 0..80 {
        let shadow = Shadow { x: 0., y: 0., blur: 8., spread: 0., color: BLACK, inset: false };
        let skin = Skin { shadows: vec![shadow], ..Skin::default() };
        c.draw_changes(|c| c.skin(rect(10., 10., 20. + width as f32, 60.), &skin));
    }
    let all: usize = c.shadows.iter().map(|(_, it)| it.data_as_u8_slice().len() / 4).sum();
    assert!(c.shadows.len() > 1 && all <= 200 * 150, "{} with {all}", c.shadows.len());
}

#[test]
fn a_shadow_out_of_parts_is_the_same_as_a_whole_one() {
    let sizes = [(20., 20.), (30., 140.), (150., 24.), (130., 100.), (170., 110.)];
    for (radius, blur) in [(0., 6.), (9., 14.), (4., 30.)] {
        let mut kept = Canvas::new(200., 150., 1.5);
        for (w, h) in sizes {
            let shadow = Shadow { x: 0., y: 0., blur, spread: 0., color: BLACK, inset: false };
            let skin = Skin { shadows: vec![shadow], radius: [radius; 4], ..Skin::default() };
            let place = rect(15., 20., w, h);
            kept.draw_changes(|c| {
                draw_ground(c);
                c.skin(place, &skin);
            });
            let mut whole = Canvas::new(200., 150., 1.5);
            whole.begin();
            draw_ground(&mut whole);
            whole.ctx.set_paint(paint(BLACK));
            let k = whole.snap(place);
            whole.ctx.fill_blurred_rounded_rect(&k, radius * 1.5, blur * 0.75);
            whole.finish();
            let difference = difference(&kept, &whole);
            assert!(difference <= SAME, "{w} by {h}, {radius} and {blur}: {difference}");
        }
    }
}
