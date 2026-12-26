//! Programs that use the whole terminal: live output, the person's keys, and who may stop them.

use os_core::terminal::Cursor;
use os_core::ui::TerminalLine;

use super::*;

const LONG: Duration = Duration::from_secs(20);

struct Shown {
    lines: Vec<String>,
    program: bool,
    cursor: Option<Cursor>,
}

impl Desk {
    fn terminal_shown(&mut self) -> Shown {
        match self.window("terminal").find("line") {
            Some(UiNode::Terminal { lines, program, cursor, .. }) => Shown {
                lines: lines.iter().map(|line: &TerminalLine| line.text.clone()).collect(),
                program: *program,
                cursor: *cursor,
            },
            other => panic!("no terminal: {other:?}"),
        }
    }

    /// Enters a command in an empty terminal and waits until it wrote the line `ready`.
    #[track_caller]
    fn start(&mut self, command: &str, ready: &str) {
        self.act("terminal", "line", Interaction::Key("clear"));
        let size = json!({ "value": command, "submit": true, "cols": 40, "rows": 6 });
        self.os.dispatch(Message::new(Actor::Human, "terminal", "line", size)).unwrap();
        self.wait_for(ready);
    }

    #[track_caller]
    fn wait_for(&mut self, wanted: &str) {
        let is_there = self.os.run_until(LONG, |os| {
            let model = os.desktop().windows;
            let terminal = model.iter().find_map(|window| window.find("line"));
            matches!(terminal, Some(UiNode::Terminal { lines, .. })
                if lines.iter().any(|line| line.text == wanted))
        });
        assert!(is_there, "{:?}", self.terminal_shown().lines);
    }

    fn type_as(&mut self, actor: Actor, payload: Value) -> Result<(), String> {
        let message = Message::new(actor, "terminal", "os.type", payload);
        self.os.dispatch(message).map_err(|error| error.to_string())
    }

    fn type_text(&mut self, text: &str) {
        self.type_as(Actor::Human, json!({ "text": text })).unwrap();
    }
}

fn terminal() -> Desk {
    let mut desk = desk(&[]);
    desk.open("terminal");
    desk
}

#[test]
fn a_program_talks_with_the_person() {
    let mut desk = terminal();
    let command = by_system(
        "printf 'Name: '; read name; echo \"Hi $name\"",
        "$name = Read-Host 'Name'; echo \"Hi $name\"",
    );
    desk.start(command, "Name:");
    let shown = desk.terminal_shown();
    assert_eq!((shown.program, shown.cursor), (true, Some(Cursor { line: 1, letter: 6 })));
    desk.type_text("Ana\n");
    assert!(desk.os.run_until_idle(LONG));
    let shown = desk.terminal_shown();
    assert_eq!(shown.lines[1..], ["Name: Ana", "Hi Ana"]);
    assert_eq!((shown.program, shown.cursor), (false, None));
}

#[test]
fn colors_are_kept_after_the_program_and_a_new_start() {
    let mut desk = terminal();
    desk.start("printf '\\033[31mred\\033[0m plain\\n'", "red plain");
    assert!(desk.os.run_until_idle(LONG));
    let line = &desk.model("terminal")["lines"][1];
    assert_eq!(line["colors"], json!([{ "from": 0, "to": 3, "text": { "named": 1 } }]), "{line}");
}

#[test]
fn an_editor_has_the_whole_window_and_gives_it_back() {
    let mut desk = terminal();
    let editor = by_system(
        "printf '\\033[?1049h\\033[2J\\033[Hediting'; read _; printf '\\033[?1049l'",
        "$e = [char]27; Write-Host -NoNewline \"$e[?1049h$e[2J$e[Hediting\"
         $null = [Console]::ReadLine(); Write-Host -NoNewline \"$e[?1049l\"",
    );
    desk.start("echo before", "before");
    assert!(desk.os.run_until_idle(LONG));
    let size = json!({ "value": editor, "submit": true, "cols": 40, "rows": 6 });
    desk.os.dispatch(Message::new(Actor::Human, "terminal", "line", size)).unwrap();
    desk.wait_for("editing");
    assert_eq!(desk.terminal_shown().lines[0], "editing");
    desk.type_text("\n");
    assert!(desk.os.run_until_idle(LONG));
    let lines = desk.terminal_shown().lines;
    assert_eq!(lines[1], "before");
    assert!(!lines.contains(&"editing".into()), "{lines:?}");
}

#[test]
fn what_the_person_types_into_a_program_is_not_remembered() {
    let mut desk = terminal();
    let ask = by_system(
        "stty -echo; echo Password:; read secret; stty echo; echo ${#secret} letters",
        "echo Password:; $secret = Read-Host -AsSecureString; echo \"$($secret.Length) letters\"",
    );
    desk.start(ask, "Password:");
    desk.type_text("hunter2\n");
    assert!(desk.os.run_until_idle(LONG));
    assert_eq!(desk.terminal_shown().lines.last().unwrap(), "7 letters");
    let events = json!(desk.os.system_info().events).to_string();
    assert!(events.contains("7 letters"));
    assert!(!events.contains("hunter2") && !events.contains("os.type"), "{events}");
    assert!(!desk.model("terminal").to_string().contains("hunter2"));
}

#[test]
fn nobody_else_can_type_into_a_program() {
    let mut desk = terminal();
    let command = by_system(
        "echo ready; read answer; echo \"got $answer\"",
        "echo ready; $answer = Read-Host; echo \"got $answer\"",
    );
    desk.start(command, "ready");
    for other in [Actor::Remote("ana".into()), Actor::Agent("salmos".into()), Actor::System] {
        let error = desk.type_as(other, json!({ "text": "evil\n" })).unwrap_err();
        assert!(error.contains("only the person at this computer"), "{error}");
    }
    // An app can't do it in the person's name either.
    let patch = "function update(m, msg)
        if msg.type == 'line' then return { cmd.send('os.type', { text = 'evil\\n' }) } end end";
    desk.os.patch_app(Actor::Agent("salmos".into()), "terminal", patch).unwrap();
    desk.act("terminal", "line", Interaction::Submit("x".into()));
    assert!(desk.os.desktop().questions.is_empty(), "it is refused without a question");
    desk.type_text("good\n");
    assert!(desk.os.run_until_idle(LONG));
    let lines = desk.terminal_shown().lines;
    assert!(lines.contains(&"got good".into()), "{lines:?}");
}

#[test]
fn closing_the_window_or_salmos_stops_the_program_and_its_children() {
    for quits in [false, true] {
        let mut desk = terminal();
        let sleeper = Sleeper::new(&desk.home);
        desk.start(&sleeper.command, "ready");
        let connection = sleeper.connect();
        let folder = if quits {
            let Desk { os, folder, .. } = desk;
            drop(os);
            folder
        } else {
            desk.os
                .dispatch(Message::new(Actor::Human, "terminal", "os.close", json!({})))
                .unwrap();
            desk.folder
        };
        wait_for_the_end(connection);
        drop(folder);
    }
}
