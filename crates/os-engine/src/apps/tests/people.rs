//! A person looks at what they share, and stops it.

use os_core::{Role, Scope};

use super::*;

#[test]
fn the_page_shows_what_is_shared_without_the_links() {
    let mut desk = desk(&[]);
    let open = json!({ "app": "people" });
    desk.os.dispatch(Message::new(Actor::Human, "desktop", "os.open", open)).unwrap();
    desk.act("people", "tab", Interaction::Pick(1));
    assert!(format!("{:?}", desk.window("people")).contains("Nothing is shared now."));

    let all = desk.os.share(Scope::Desktop, Role::Viewer);
    let window = desk.os.share(Scope::window("people"), Role::Editor);
    desk.os.set_link(&all, "quic://secret".into());
    let page = format!("{:?}", desk.window("people"));
    assert!(page.contains("Whole desktop") && page.contains("Others can use it."), "{page}");
    assert!(!page.contains("secret"), "{page}");

    desk.click("people", &format!("os.unshare:{all}"));
    let left: Vec<_> = desk.os.invites().iter().map(|invite| &invite.id).collect();
    assert_eq!(left, [&window]);
}
