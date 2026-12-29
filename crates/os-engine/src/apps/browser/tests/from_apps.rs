//! A page that an app opens, such as a window with facts from the web and a link to where they are from.

use super::*;

const FACTS: &str = r#"
app = { title = "Facts", capabilities = { "fs_read" } }
function init() return { error = "" } end
function update(m, msg)
  if msg.type == "page" then return m, { cmd.open(msg.arg) } end
  if msg.type == "later" then return m, { cmd.schedule(0, "page", { arg = "https://shop.example/" }) } end
  if msg.type == "effect_failed" then m.error = msg.error end
  return m
end
function view(m)
  return Window("Facts", { Text(m.error), Button("page:https://shop.example/hours", "Shop"), Button("later", "Later") })
end"#;

/// What the person does in the window of the app.
fn click(desk: &mut Desk, widget: &str) {
    let message = Interaction::Click.into_message(Actor::Human, "facts", widget);
    desk.os.dispatch(message).unwrap();
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
}

#[test]
fn a_click_opens_the_page_after_the_person_saw_the_address() {
    let mut desk = desk();
    desk.os.open_app_from_source(Actor::Human, "facts", FACTS).unwrap();
    click(&mut desk, "page:https://shop.example/hours");
    let (question, address) = desk.question().unwrap();
    assert!(question.contains("open a web page"), "{question}");
    assert_eq!((address.as_str(), desk.actions()), ("https://shop.example/hours", vec![]));
    desk.answer("os.permit");
    let url = "https://shop.example/hours".to_string();
    assert!(desk.actions().contains(&PageAction::Open { url }));
    click(&mut desk, "later");
    let error = desk.os.app("facts").unwrap().state_json()["error"].to_string();
    assert!(error.contains("only after somebody clicked") && desk.question().is_none(), "{error}");
}
