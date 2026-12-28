//! The results of the search in the agent box.

use os_core::{Actor, AgentStatus, Found, IconName, Message};

use super::*;
use crate::ui::agent_box::{ASK_ROW, FOUND, numbered};
use crate::ui::view_state::{BOX_INPUT, BoxState, DESKTOP};

fn found(title: &str) -> Found {
    Found {
        icon: IconName::File,
        title: title.into(),
        detail: "a very long line that matched ".repeat(9),
        by_name: true,
        message: Message::new(Actor::Human, DESKTOP, "os.open", Value::Null),
        fill: None,
    }
}

fn view(titles: &[&str], picked: Option<usize>) -> ViewState {
    let found = titles.iter().map(|title| found(title)).collect();
    let agent_box = BoxState {
        open: true,
        draft: "bud".into(),
        can_search: true,
        found,
        picked,
        ..BoxState::default()
    };
    ViewState { agent_box, ..ViewState::default() }
}

fn desktop(connected: bool) -> Desktop {
    Desktop { agent: AgentStatus { connected, ..AgentStatus::default() }, ..Desktop::default() }
}

/// What the key does, as it is written before it.
fn enter(layout: &ScreenLayout) -> &'static str {
    let Parts::AgentBox(part) = &layout.agent_box[0].parts else { panic!("no box") };
    part.enter
}

#[test]
fn results_are_above_the_input_and_can_be_clicked() {
    let view = view(&["budget.csv", "buds.txt"], Some(0));
    for theme in &Themes::built_in().all() {
        let desktop = desktop(true);
        let layout = layout_desktop(&desktop, theme, &view, 960, 600);
        let top = |id: &str| layout.find(DESKTOP, id).unwrap().rect.y;
        let ids = [numbered(FOUND, 0), numbered(FOUND, 1), ASK_ROW.into(), BOX_INPUT.into()];
        assert!(ids.iter().map(|id| top(id)).is_sorted(), "{}", theme.id);
        for id in &ids[..3] {
            let row = layout.find(DESKTOP, id).unwrap();
            assert!(layout.agent_box[0].rect.contains(row.rect.x, row.rect.y));
            let Some(Hit::Button(key)) = hit_center(&layout, row) else { panic!("{id}") };
            assert_eq!(key.widget, *id);
        }
    }
}

#[test]
fn the_box_says_what_enter_does() {
    let theme = theme("shadcn");
    let shown = |connected, view: &ViewState| {
        enter(&layout_desktop(&desktop(connected), &theme, view, 1280, 720))
    };
    assert_eq!(shown(true, &view(&["a"], Some(0))), "Open");
    assert_eq!(shown(true, &view(&["a"], None)), "Ask");
    assert_eq!(shown(true, &view(&[], None)), "Ask");
    let mut name = view(&["Marta"], Some(0));
    name.agent_box.found[0].fill = Some("ask @marta ".into());
    assert_eq!(shown(true, &name), "Insert");
    let mut empty = view(&[], None);
    empty.agent_box.draft.clear();
    assert_eq!(shown(true, &empty), "");
    assert_eq!(shown(false, &view(&["a"], Some(0))), "Open");
}

#[test]
fn without_an_agent_the_box_still_finds_things() {
    let (desktop, theme) = (desktop(false), theme("shadcn"));
    let mut view = view(&["a"], Some(0));
    let layout = layout_desktop(&desktop, &theme, &view, 1280, 720);
    assert!(layout.find(DESKTOP, BOX_INPUT).is_some() && layout.find(DESKTOP, ASK_ROW).is_some());
    view.agent_box.can_search = false;
    let layout = layout_desktop(&desktop, &theme, &view, 1280, 720);
    assert!(layout.find(DESKTOP, BOX_INPUT).is_none());
}
