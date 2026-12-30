//! What an app from the drawer may do as a part of another window.

use super::*;

const AROUND: &str = r#"
app = { title = "Around", capabilities = { "show_apps" } }
function init() return { show = "today" } end
function update(m, msg) return m end
function view(m) return Window("Around", { Part("sky", "sky", m.show) }) end
"#;
/// It asks its website for what the window around it wants to show.
const SKY: &str = r#"
app = { title = "Sky", sites = { "a.example" }, parts = { day = "a day" } }
function init() return { warm = "?" } end
function update(m, msg)
  if msg.type == "part" then return m, { cmd.fetch("https://a.example/" .. msg.show) } end
  if msg.type == "fetched" then m.warm = msg.data.degrees end
  return m
end
function view(m, name) return Window("Sky", { Text("It is " .. m.warm) }) end
"#;

/// An app of the person asks its website without a question. In a window that an agent just made, the agent could
/// have chosen the address, so the person is asked.
#[test]
fn a_window_that_nobody_kept_asks_before_an_app_uses_its_website() {
    let mut desk = TestDesk::with_weather();
    let id = desk.os.open_app_from_source(agent(), "sky", SKY).unwrap();
    desk.person(&id, "os.save_app", json!({}));
    desk.person(&id, "os.close", json!({}));

    let around = desk.os.open_app_from_source(agent(), "around", AROUND).unwrap();
    assert!(desk.question().is_some());
    assert_eq!(desk.model("around/sky")["warm"], "?");
    desk.person(&around, "os.save_app", json!({}));
    desk.person(&around, "os.close", json!({}));
    assert_eq!(desk.question(), None);

    desk.open("around");
    assert!(desk.os.run_until_idle(std::time::Duration::from_secs(10)));
    assert_eq!(desk.question(), None);
    let last = desk.info().windows.pop().unwrap().id;
    assert_eq!(desk.model(&format!("{last}/sky"))["warm"], 21);
}
