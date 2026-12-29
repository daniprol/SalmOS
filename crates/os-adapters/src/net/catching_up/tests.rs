//! One viewer without a network.

use os_core::PictureFit;
use os_core::remote::WIRE;
use serde_json::{Value, json};

use super::*;
use crate::net::packing;

fn desktop(children: Vec<UiNode>) -> Desktop {
    Desktop { windows: vec![UiNode::window("Notes", children)], ..Desktop::default() }
}

fn picture(color: u32) -> UiNode {
    let pixels = (0..6000).map(|n| color + n % 9).collect();
    UiNode::BitmapBox { w: 100, h: 60, pixels, fit: PictureFit::None, id: String::new() }
}

/// A text that can't be zipped to much less.
fn noise(length: u32, seed: u32) -> UiNode {
    let mut state = seed;
    let mut letter = || {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        char::from(b'0' + (state >> 16 & 63) as u8)
    };
    let text: String = (0..length).map(|_| letter()).collect();
    serde_json::from_value(json!({ "type": "text", "content": text })).unwrap()
}

async fn next(viewer: &mut Viewer, published: &Published) -> Vec<NetPacket> {
    let packets = viewer.next(published, People::new()).await.unwrap();
    packets.into_iter().map(|it| packing::read(it, 1_000_000).unwrap()).collect()
}

fn subscribed(wire: u32, pictures: bool) -> Viewer {
    let mut viewer = Viewer::new(wire);
    viewer.subscribe(pictures);
    viewer
}

#[tokio::test]
async fn a_slow_viewer_skips_what_is_old() {
    let mut viewer = subscribed(WIRE, true);
    let first = Published::default().next(desktop(vec![noise(200_000, 1)]));
    assert!(matches!(
        next(&mut viewer, &first).await[..],
        [NetPacket::Snapshot { version: 1, .. }]
    ));
    assert!(next(&mut viewer, &first).await.is_empty());
    let second = first.next(desktop(vec![noise(10, 2)]));
    assert!(next(&mut viewer, &second).await.is_empty(), "the first is still on its way");
    assert!(viewer.wants_a_look_at().is_some());

    let last = second.next(desktop(vec![noise(10, 3)]));
    viewer.got(1);
    let packets = next(&mut viewer, &last).await;
    let [NetPacket::Patch { version: 2, ops }] = &packets[..] else { panic!("{packets:?}") };
    assert!(format!("{ops:?}").len() < 200, "only the last one");
    // As long as little is on the way, nothing waits.
    let more = last.next(desktop(vec![noise(10, 4)]));
    assert_eq!(next(&mut viewer, &more).await.len(), 1);
    viewer.got(3);
    assert_eq!(viewer.wants_a_look_at(), None);
}

#[tokio::test]
async fn a_picture_goes_once_and_before_what_needs_it() {
    let mut viewer = subscribed(WIRE, true);
    let first = Published::default().next(desktop(vec![picture(1), picture(1)]));
    let packets = next(&mut viewer, &first).await;
    let [NetPacket::Picture { name, .. }, NetPacket::Snapshot { desktop: json, .. }] = &packets[..]
    else {
        panic!("{packets:?}")
    };
    assert_eq!(json["windows"][0]["children"][1]["pixels"], json!(name.0));

    // After a picture, there is a rest.
    let second = first.next(desktop(vec![picture(1), picture(50), noise(10, 1)]));
    assert!(next(&mut viewer, &second).await.is_empty());
    assert!(viewer.wants_a_look_at().is_some());
    viewer.rests_until = None;
    let packets = next(&mut viewer, &second).await;
    assert!(matches!(packets[..], [NetPacket::Picture { .. }, NetPacket::Patch { .. }]));

    // The viewer forgets a picture that isn't on the desktop, so it goes again.
    viewer.rests_until = None;
    let third = second.next(desktop(vec![picture(50)]));
    assert_eq!(next(&mut viewer, &third).await.len(), 1);
    let fourth = third.next(desktop(vec![picture(1)]));
    assert_eq!(next(&mut viewer, &fourth).await.len(), 2);
}

#[tokio::test]
async fn older_viewers_get_what_they_know() {
    let mut viewer = subscribed(0, true);
    let first = Published::default().next(desktop(vec![picture(1), noise(5000, 1)]));
    let packets = viewer.next(&first, People::new()).await.unwrap();
    let [Packet::Text(text)] = &packets[..] else { panic!() };
    let json: Value = serde_json::from_str(text).unwrap();
    let read: Desktop = serde_json::from_value(json["desktop"].clone()).unwrap();
    assert_eq!(read, *first.desktop);
    // They never say what has arrived, so nothing waits for that.
    let mut text = noise(5000, 1);
    let UiNode::Text { content, .. } = &mut text else { panic!() };
    content.push('x');
    let second = first.next(desktop(vec![picture(1), text]));
    let packets = viewer.next(&second, People::new()).await.unwrap();
    let [Packet::Text(text)] = &packets[..] else { panic!() };
    let ops = serde_json::from_str::<Value>(text).unwrap()["ops"].take();
    assert_eq!((ops.as_array().unwrap().len(), &ops[0]["op"]), (1, &json!("set")));
    assert_eq!(viewer.wants_a_look_at(), None);
}

#[tokio::test]
async fn nobody_looks_so_no_pictures() {
    let mut viewer = subscribed(WIRE, false);
    let published = Published::default().next(desktop(vec![picture(1)]));
    assert!(matches!(next(&mut viewer, &published).await[..], [NetPacket::Snapshot { .. }]));
    viewer.subscribe(true);
    let packets = next(&mut viewer, &published).await;
    let [NetPacket::Picture { .. }, NetPacket::Snapshot { version: 2, .. }] = &packets[..] else {
        panic!("{packets:?}")
    };
}

#[test]
fn only_windows_that_a_viewer_has_are_named() {
    let mut shown = desktop(Vec::new());
    let UiNode::Window { id, .. } = &mut shown.windows[0] else { panic!() };
    *id = "notes".into();
    let look = |name: &str, window: &str| (name.to_string(), Some(window.to_string()));
    let mut all = People::from([look("ana", "notes"), look("ben", "mail"), look("me", "notes")]);
    all.insert("eve".into(), None);
    assert_eq!(who_looks(&all, "me", &shown), People::from([look("ana", "notes")]));
}
