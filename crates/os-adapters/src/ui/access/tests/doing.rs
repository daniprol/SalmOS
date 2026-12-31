//! What a person can do with a screen reader.

use accesskit::{TextPosition, TextSelection};
use os_core::Interaction;

use super::*;

fn form() -> Listener {
    listener(json!([
        { "type": "button", "id": "save", "label": "Save" },
        { "type": "checkbox", "id": "paid", "label": "Paid", "checked": false },
        { "type": "slider", "id": "budget", "value": 30, "min": 0, "max": 100, "step": 5 },
        { "type": "list", "id": "rows", "items": ["one", "two"], "selected_index": 0 },
        { "type": "select", "id": "city", "options": ["Rome", "Vigo"], "selected_index": 0 },
        { "type": "input", "id": "words", "value": "red\ngreen blue", "rows": 4 },
    ]))
}

fn sent(messages: Vec<Message>) -> Vec<(String, Value)> {
    messages.into_iter().map(|it| (it.msg_type, it.payload)).collect()
}

fn expected(id: &str, interaction: Interaction) -> Vec<(String, Value)> {
    sent(vec![interaction.into_message(os_core::Actor::Human, "app", id)])
}

#[test]
fn pressing_does_the_same_as_a_click() {
    let mut it = form();
    assert_eq!(sent(it.press("Save")), expected("save", Interaction::Click));
    assert_eq!(sent(it.press("Paid")), expected("paid", Interaction::Toggle(true)));
    assert_eq!(sent(it.press("two")), expected("rows", Interaction::Pick(1)));
    assert_eq!(it.press("Close")[0].msg_type, "os.close");
}

#[test]
fn a_choice_opens_and_takes_an_item() {
    let mut it = form();
    let combo = it.told_role(Role::ComboBox);
    assert_eq!(it.ask(combo, Action::Expand, None), []);
    assert_eq!(it.focus(), "ListBoxOption \"Rome\" (selected, 1 of 2)");
    assert_eq!(sent(it.press("Vigo")), expected("city", Interaction::Pick(1)));
    assert!(it.controller.view.open.is_none());
}

#[test]
fn a_slider_goes_in_its_own_steps() {
    let mut it = form();
    let slider = it.told_role(Role::Slider);
    let more = it.ask(slider, Action::Increment, None);
    assert_eq!(sent(more), expected("budget", Interaction::Slide(35.0)));
    it.now_ms += 5000;
    it.hear();
    let far = it.ask(slider, Action::SetValue, Some(ActionData::NumericValue(1e9)));
    assert_eq!(sent(far), expected("budget", Interaction::Slide(100.0)));
}

#[test]
fn words_are_selected_and_replaced() {
    let mut it = form();
    it.hear();
    let run = it.told().nodes.iter().find(|(_, node)| node.value() == Some("green blue"));
    let run = run.unwrap().0;
    let text = it.told_role(Role::MultilineTextInput);
    let place = |character_index| TextPosition { node: run, character_index };
    let selection = TextSelection { anchor: place(0), focus: place(5) };
    it.ask(text, Action::SetTextSelection, Some(ActionData::SetTextSelection(selection)));
    it.hear();
    let node = it.told().nodes.iter().find(|(id, _)| *id == text).unwrap().1.clone();
    assert_eq!(node.text_selection(), Some(selection).as_ref());
    let written = it.ask(text, Action::ReplaceSelectedText, Some(ActionData::Value("dark".into())));
    assert_eq!(written[0].payload["value"], "red\ndark blue");
}

#[test]
fn a_question_can_only_be_answered_after_a_moment() {
    let mut it = form();
    it.desktop.questions.push(node(json!({
        "type": "permission", "id": "q1", "actor": "agent", "action": "Notes wants to delete a.txt",
        "detail": "", "because": ""
    })));
    it.hear();
    assert_eq!(it.focus(), "Button \"Deny\"");
    assert!(it.hear().contains("AlertDialog \"Permission needed, Notes wants to delete a.txt\""));
    let (allow, save) = (it.find("Allow once").0, it.find("Save").0);
    it.now_ms -= 1000;
    assert_eq!(it.ask(allow, Action::Click, None), [], "too early");
    assert_eq!(it.ask(save, Action::Click, None), [], "behind the question");
    let answer = it.ask(allow, Action::Click, None);
    assert_eq!(answer[0].msg_type, "os.permit");
}

#[test]
fn what_is_gone_can_not_be_pressed() {
    let mut it = form();
    let save = it.find("Save").0;
    it.desktop.windows.clear();
    it.hear();
    assert_eq!(it.ask(save, Action::Click, None), []);
}

impl Listener {
    fn told_role(&mut self, role: Role) -> NodeId {
        self.hear();
        self.told().nodes.iter().find(|(_, node)| node.role() == role).unwrap().0
    }
}
