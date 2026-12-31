//! Runs the real `salmos` program without a window, the way a person, a script or a model does.

use std::fs;
use std::io::{BufRead, BufReader, Lines, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Output, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use os_adapters::net::{Link, NetworkTransport, RemoteDesktop};
use os_adapters::ui::fit_check;
use os_core::{Actor, Desktop, Message, UiNode};
use serde_json::{Value, json};
use tempfile::TempDir;

/// More than anything here ever needs. Only a bug makes a test wait this long.
const PATIENCE: Duration = Duration::from_secs(30);

/// A computer of its own in a temporary folder. It can be started many times.
struct Computer {
    folder: TempDir,
}

impl Computer {
    fn new() -> Self {
        Computer { folder: tempfile::tempdir().unwrap() }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn salmos(&self, flags: &[&str]) -> Command {
        let apps = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps");
        let mut command = Command::new(env!("CARGO_BIN_EXE_salmos"));
        command.current_dir(self.folder.path()).arg("--headless").arg("--apps").arg(apps);
        // The tests must not find or change the keys of whoever runs them.
        command.arg("--keys").arg(self.path("keys.json"));
        for name in ["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "GEMINI_API_KEY", "SALMOS_BRAIN_KEY"] {
            command.env_remove(name);
        }
        command.args(flags);
        command
    }

    /// Runs commands with `--run` and returns what they printed.
    fn run(&self, flags: &[&str], commands: &[&str]) -> Output {
        let mut program = self.salmos(flags);
        commands.iter().for_each(|command| {
            program.args(["--run", command]);
        });
        program.output().unwrap()
    }

    /// Like `run`, for commands that must all work.
    fn run_ok(&self, flags: &[&str], commands: &[&str]) -> String {
        let output = self.run(flags, commands);
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        assert!(output.status.success(), "{text}{}", String::from_utf8_lossy(&output.stderr));
        text
    }
}

/// A started program with open pipes. It is stopped at the end of the test, whatever happens.
struct Pipes {
    child: Child,
    stdin: ChildStdin,
    stdout: Lines<BufReader<ChildStdout>>,
}

impl Pipes {
    fn open(mut command: Command) -> Self {
        let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap()).lines();
        Pipes { child, stdin, stdout }
    }

    fn write(&mut self, line: impl ToString) {
        writeln!(self.stdin, "{}", line.to_string()).unwrap();
    }

    fn read(&mut self) -> String {
        self.stdout.next().expect("the program ended").unwrap()
    }

    fn read_json(&mut self) -> Value {
        let line = self.read();
        serde_json::from_str(&line).unwrap_or_else(|_| panic!("not JSON: {line}"))
    }

    /// The result of the next command, when no question comes before it.
    fn output(&mut self) -> String {
        let line = self.read_json();
        line["output"].as_str().unwrap_or_else(|| panic!("not an output: {line}")).into()
    }
}

impl Drop for Pipes {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn the_first_start_shows_a_welcome() {
    let computer = Computer::new();
    let screen = computer.run_ok(&[], &["windows", "tree"]);
    assert!(screen.starts_with("notes \"Welcome\""), "{screen}");
    assert!(screen.contains("theme=upstream"));
    assert!(screen.contains("This is your desktop."));
}

#[test]
fn a_preview_changes_the_theme() {
    let computer = Computer::new();
    let commands = ["open settings", "tree", "click settings theme:win95", "tree"];
    let screen = computer.run_ok(&[], &commands);
    assert!(screen.contains("theme=win95"), "{screen}");
}

#[test]
fn a_restart_brings_back_windows_theme_text_and_undo() {
    let computer = Computer::new();
    computer.run_ok(
        &["--theme", "win95"],
        &[
            "click notes new",
            "type notes title Groceries",
            "type notes body salmon\\ndill",
            "send notes save",
            "assert Saved",
            "send notes os.move {\"x\":200,\"y\":60}",
            "open terminal",
        ],
    );
    let saved = fs::read_to_string(computer.path("workspace/notes/Groceries.txt")).unwrap();
    assert_eq!(saved, "salmon\ndill");

    let screen = computer.run_ok(&[], &["windows", "tree"]);
    assert!(screen.contains("notes \"Groceries\" at 200,60"), "{screen}");
    assert!(screen.contains("terminal \"Terminal\""));
    assert!(screen.contains("theme=win95"));
    assert!(screen.contains("dill"));

    // The save and its file are one step, and the text is another.
    computer.run_ok(&[], &["undo", "assert dill"]);
    assert!(!computer.path("workspace/notes/Groceries.txt").exists());
    let screen = computer.run_ok(&[], &["undo", "tree"]);
    assert!(!screen.contains("dill"), "{screen}");
    computer.run_ok(&[], &["redo", "redo", "assert dill"]);
    assert!(computer.path("workspace/notes/Groceries.txt").exists());
}

#[test]
fn a_restart_keeps_the_folder_of_files_and_the_lines_of_the_terminal() {
    let computer = Computer::new();
    computer.run_ok(
        &[],
        &[
            "type notes body something to redo",
            "undo",
            "open files",
            "double-click files pick 0",
            "open terminal",
            "submit terminal line cd notes",
            "submit terminal line echo $((6 * 7))",
            "send notes os.minimize",
        ],
    );
    let screen = computer.run_ok(&[], &["windows", "tree", "redo", "state notes"]);
    assert!(screen.starts_with("notes \"Notes\" minimized\n"), "{screen}");
    assert!(screen.contains("files \"notes\"") && screen.contains("Welcome.txt"), "{screen}");
    assert!(screen.contains("terminal #line \"~/notes $\"\n"), "{screen}");
    assert!(screen.contains("| ~/notes $ echo $((6 * 7))\n") && screen.contains("| 42\n"));
    assert!(screen.contains("something to redo"), "a start is not a change");
}

#[test]
fn a_browser_that_is_not_there_is_an_error() {
    let commands = ["open browser", "submit browser address a.example", "tree"];
    let screen = Computer::new().run_ok(&["--browser", "/no/such/program"], &commands);
    assert!(screen.contains("did not start") && screen.contains("/no/such/program"), "{screen}");
}

#[test]
fn a_script_can_use_a_program_that_asks_something() {
    let ask = if cfg!(windows) {
        "submit terminal line $name = Read-Host 'Name'; echo \"Hi $name\""
    } else {
        "submit terminal line printf 'Name: '; read name; echo \"Hi $name\""
    };
    let screen =
        Computer::new().run_ok(&[], &["open terminal", ask, "write Ana", "key enter", "tree"]);
    assert!(screen.contains("a program is still running"), "{screen}");
    assert!(screen.contains("| Name: Ana\n    | Hi Ana\n"), "{screen}");
}

#[test]
fn the_demo_brain_patches_a_live_app_and_undo_takes_it_back() {
    let computer = Computer::new();
    let brain = ["--brain", "mock"];
    computer.run_ok(&brain, &["ask notes add a word count", "assert Words: "]);
    computer.run_ok(&brain, &["assert Words: ", "undo"]);
    assert!(!computer.run(&brain, &["assert Words: "]).status.success());
}

/// Everything through the keyboard and the mouse, as in the window.
#[test]
fn the_agent_box_works_with_the_keyboard_and_the_mouse() {
    let computer = Computer::new();
    let demo = &["--brain", "demo"];
    let ask = ["key ctrl+k", "write show a word count", "ascii", "key enter", "ascii"];
    let screen = computer.run_ok(demo, &ask);
    assert!(screen.contains("show a word count"), "{screen}");
    let (_, answered) = screen.split_once("agent: The number of words").unwrap();
    assert!(answered.contains("The number of words") && answered.contains("[Undo]"), "{screen}");

    let screen = computer.run_ok(demo, &["mouse-click desktop box.ask", "ascii"]);
    assert!(screen.contains("Ask about Welcome"), "{screen}");
    let screen = computer.run_ok(demo, &["key ctrl+k", "key escape", "ascii"]);
    assert!(!screen.contains("Ask about Welcome"), "{screen}");
    let closed = computer.run(demo, &["mouse-click desktop box.window"]);
    assert!(!closed.status.success(), "the box is closed");
}

#[test]
fn the_right_button_and_a_double_click_work_as_in_the_window() {
    let computer = Computer::new();
    let screen = computer.run_ok(
        &[],
        &[
            "open notes",
            "submit notes title salmon soup",
            // It selects the last word.
            "mouse-double-click notes title",
            "right-click notes title",
            "key down",
            "key enter",
            "assert input #title \"salmon \"",
            "right-click notes title",
            "ascii",
            // What can't be chosen is left out, so this is Paste.
            "key down",
            "key enter",
            "assert input #title \"salmon soup\"",
        ],
    );
    assert!(screen.contains("(Copy)  Ctrl+C") && screen.contains(" Paste  Ctrl+V"), "{screen}");
}

#[test]
fn a_place_can_be_an_entry_and_the_mouse_can_carry_something() {
    let computer = Computer::new();
    std::fs::create_dir(computer.path("work")).unwrap();
    for number in 10..60 {
        std::fs::write(computer.path(&format!("work/{number}.txt")), "").unwrap();
    }
    let workspace = &["--workspace", "work"];
    let screen = computer.run_ok(
        workspace,
        &[
            "open files",
            // It is further down than the window shows.
            "mouse-click files pick 45",
            "events",
            "drag files pick 45 to files pick 2",
            "drag desktop os.open:notes to desktop os.open:files",
            "mouse-double-click desktop os.open:notes",
            "windows",
        ],
    );
    assert!(screen.contains("files: pick {\"index\":45"), "{screen}");
    assert!(screen.contains("notes \""), "{screen}");
    let gone = computer.run(workspace, &["open files", "mouse-click files pick 77"]);
    let text = String::from_utf8_lossy(&gone.stdout).into_owned();
    assert!(text.contains("`files pick 77` is not on the screen"), "{text}");
}

#[test]
fn a_script_with_an_error_fails_and_explains_it() {
    let computer = Computer::new();
    for (command, reason) in [
        ("assert flying pigs", "`flying pigs` is not on the desktop"),
        ("click notes fly", "has no widget `fly`"),
        ("click todo clear_done", "the button is disabled"),
        ("pick notes pick 7", "there are only 1 entries"),
        ("fly", "unknown command `fly`"),
    ] {
        let output = computer.run(&[], &["open todo", command, "assert Notes"]);
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        assert_eq!(output.status.code(), Some(1), "{command}");
        assert!(text.contains(reason) && text.ends_with("ok\n"), "{text}");
    }
    let output = computer.run(&["--theme", "nope"], &["tree"]);
    assert!(String::from_utf8_lossy(&output.stderr).contains("win95"));
}

#[test]
fn a_screenshot_is_a_png_of_the_right_size() {
    let computer = Computer::new();
    let size = |name: &str| {
        let png = fs::read(computer.path(name)).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let number = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        (number(16), number(20))
    };
    let commands = ["screenshot a.png", "screenshot b.png 1", "screenshot c.png 1.5"];
    computer.run_ok(&[], &commands);
    assert_eq!([size("a.png"), size("b.png")], [(2560, 1440), (1280, 720)]);
    assert_eq!(size("c.png"), (1920, 1080));
    // On a screen of another size, a picture shows its pixels.
    computer.run_ok(&["--size", "2560x1440"], &["screenshot d.png"]);
    assert_eq!(size("d.png"), (2560, 1440));
}

#[test]
fn a_large_screen_is_sharp_and_the_scale_stays_in_the_settings() {
    let computer = Computer::new();
    let page = ["open settings", "pick settings tab 1", "tree"];
    let uhd = ["--size", "3840x2160"];
    let text = computer.run_ok(&uhd, &page);
    assert!(text.contains("At 200% that is as much room as 1920×1080."), "{text}");
    let text = computer.run_ok(&[&uhd[..], &["--scale", "1.5"]].concat(), &page);
    assert!(text.contains("At 150% that is as much room as 2560×1440."), "{text}");
    let text = computer.run_ok(&uhd, &["key ctrl+plus", page[0], page[1], page[2]]);
    assert!(text.contains("At 175%"), "it is a setting: {text}");
    let text = computer.run_ok(&uhd, &["key ctrl+0", page[0], page[1], page[2]]);
    assert!(text.contains("At 200%"), "{text}");
}

#[test]
fn a_workspace_with_the_apps_or_the_data_in_it_is_refused() {
    let computer = Computer::new();
    #[cfg(unix)]
    std::os::unix::fs::symlink(computer.path("."), computer.path("link")).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(computer.path("."), computer.path("link")).unwrap();
    for flags in [["--workspace", "."], ["--workspace", "link"], ["--workspace", ".salmos"]] {
        let output = computer.run(&flags, &["tree"]);
        assert!(!output.status.success(), "{flags:?}");
        let error = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(error.contains("Choose another folder with --workspace"), "{error}");
    }
}

#[test]
fn a_mistake_in_an_app_costs_no_text() {
    let computer = Computer::new();
    computer.run_ok(&[], &["type notes body unsaved words"]);
    fs::create_dir(computer.path("broken")).unwrap();
    fs::write(computer.path("broken/notes.lua"), "function (").unwrap();
    // The last `--apps` counts.
    let apps = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps");
    let start = |apps: &Path, command: &str| {
        let mut program = Command::new(env!("CARGO_BIN_EXE_salmos"));
        program.current_dir(computer.folder.path()).args(["--headless", "--run", command]);
        program.arg("--apps").arg(apps).output().unwrap()
    };
    let output = start(&computer.path("broken"), "assert This app can't start");
    assert!(output.status.success(), "{output:?}");
    let output = start(&apps, "assert unsaved words");
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn a_program_that_is_not_the_person_reaches_only_the_workspace() {
    let computer = Computer::new();
    fs::write(computer.path("secret.lua"), "secret words").unwrap();
    let mut pipes = Pipes::open(computer.salmos(&["--brain", "stdio"]));
    for (command, answer) in [
        ("screenshot ../secret.lua", "outside the workspace"),
        ("screenshot notes/Welcome.txt", "already exists"),
        ("screenshot shot.png", "saved shot.png"),
        ("screenshot shot.png", "already exists"),
        ("patch notes ../secret.lua", "outside the workspace"),
    ] {
        pipes.write(command);
        let output = pipes.output();
        assert!(output.contains(answer), "{command}: {output}");
    }
    assert!(computer.path("workspace/shot.png").exists());
    assert_eq!(fs::read_to_string(computer.path("secret.lua")).unwrap(), "secret words");
}

#[test]
fn a_recorded_session_plays_again_without_its_brain() {
    let (first, second) = (Computer::new(), Computer::new());
    let trace = first.path("trace.jsonl");
    let trace = trace.to_str().unwrap();
    let commands = ["ask notes add a word count", "ask notes make a timer", "tree"];
    let recorded = first.run_ok(&["--brain", "mock", "--record-brain", trace], &commands);
    assert!(recorded.contains("window #timer") && recorded.contains("Words: "), "{recorded}");
    let replayed = second.run_ok(&["--brain", &format!("replay:{trace}")], &commands);
    assert_eq!(replayed, recorded);
}

#[test]
fn a_model_plays_both_sides_over_one_pipe() {
    let computer = Computer::new();
    let mut pipes = Pipes::open(computer.salmos(&["--brain", "stdio"]));

    // The second command waits until the question of the first one is answered.
    pipes.write("ask notes delete the welcome note");
    pipes.write("permit");
    let question = pipes.read_json();
    assert_eq!(question["tier"], "architect");
    assert_eq!(question["request"]["prompt"], "delete the welcome note");
    let delete = json!({ "tool": "fs_ops", "op": "delete", "path": "notes/Welcome.txt" });
    pipes.write(json!({ "id": question["id"], "tools": [delete] }));

    let result = pipes.output();
    assert!(result.contains("question: The agent wants to delete notes/Welcome.txt"), "{result}");
    let refusal = pipes.output();
    assert!(refusal.contains("--allow-permit"), "{refusal}");

    // There is no way around it: neither a raw message nor the terminal has a person's rights.
    pipes.write("send desktop os.permit {\"arg\":\"1\"}");
    assert!(pipes.output().starts_with("error: not allowed"));
    pipes.write("open terminal");
    pipes.write("submit terminal line rm notes/Welcome.txt");
    pipes.write("quit");
    assert_eq!(pipes.output(), "opened terminal");
    pipes.output();
    assert_eq!(pipes.child.wait().unwrap().code(), Some(1), "two commands were refused");
    assert!(computer.path("workspace/notes/Welcome.txt").exists());
}

#[test]
fn a_model_learns_how_to_answer_and_can_correct_itself() {
    let computer = Computer::new();
    let film = computer.path("film");
    let flags = ["--brain", "stdio", "--film", film.to_str().unwrap()];
    let mut pipes = Pipes::open(computer.salmos(&flags));
    pipes.write("instructions");
    let instructions = pipes.output();
    for part in ["patch_window", "define_widget(\"Button\"", "\"ideas\": [", "\"tools\": []"] {
        assert!(instructions.contains(part), "{part} is missing");
    }

    pipes.write("ask notes write a title");
    assert_eq!(pipes.read_json()["id"], 1);
    pipes.write(r#"{"id": 1, "tools": [{"tool": "type", "text": "Ideas"}]}"#);
    let correction = pipes.read_json();
    assert_eq!(correction["id"], 1);
    assert!(correction["error"].as_str().unwrap().contains("unknown variant `type`"));

    let call = json!({ "tool": "send_message", "window_id": "notes", "msg_type": "title",
        "payload": { "value": "Ideas" } });
    pipes.write(format!("{:#}", json!({ "id": 1, "tools": [call] })));
    let question = pipes.read_json();
    assert_eq!(question["request"]["state"]["title"], "Ideas");
    pipes.write(json!({ "id": 2, "tools": [] }));
    assert_eq!(pipes.output(), "ok\nagent: Done. Used Notes.");
    assert!(fs::read_dir(film).unwrap().count() > 1, "a picture before and after");
}

#[test]
fn with_allow_permit_the_pipe_speaks_for_the_person() {
    let computer = Computer::new();
    let mut pipes = Pipes::open(computer.salmos(&["--brain", "stdio", "--allow-permit"]));
    pipes.write("ask desktop delete the welcome note");
    let question = pipes.read_json();
    let delete = json!({ "tool": "fs_ops", "op": "delete", "path": "notes/Welcome.txt" });
    pipes.write(json!({ "id": question["id"], "tools": [delete] }));
    assert!(pipes.output().contains("question: The agent wants to"));

    pipes.write("permit");
    let question = pipes.read_json();
    assert_eq!(question["request"]["history"][0][1]["ok"], true);
    pipes.write(json!({ "id": question["id"], "tools": [] }));
    assert_eq!(pipes.output(), "ok\nagent: Done. Deleted notes/Welcome.txt.");
    assert!(!computer.path("workspace/notes/Welcome.txt").exists());
    pipes.write("undo");
    assert_eq!(pipes.output(), "ok");
    assert!(computer.path("workspace/notes/Welcome.txt").exists());
}

#[test]
fn a_second_program_stays_away_from_the_same_data() {
    let computer = Computer::new();
    let mut first = Pipes::open(computer.salmos(&[]));
    first.write("assert Notes");
    assert_eq!(first.read(), "ok");
    let second = computer.run(&[], &["tree"]);
    assert!(!second.status.success());
    assert!(String::from_utf8_lossy(&second.stderr).contains("another SalmOS"));
    drop(first);
    computer.run_ok(&[], &["assert Notes"]);
}

/// Somebody at another computer.
struct Guest {
    remote: RemoteDesktop,
    woke: Receiver<()>,
}

impl Guest {
    /// `invitation` is a line that the host printed, with a link at the end.
    fn join(invitation: &str, name: &str) -> Self {
        let link: Link = invitation.split_whitespace().last().unwrap().parse().unwrap();
        let transport = NetworkTransport::connect(&link, name).unwrap();
        let (wake, woke) = channel();
        transport.on_wake(Box::new(move || {
            let _ = wake.send(());
        }));
        let mut guest = Guest { remote: RemoteDesktop::new(Box::new(transport)).unwrap(), woke };
        guest.wait_until(|remote| !remote.desktop().windows.is_empty());
        guest
    }

    fn wait_until(&mut self, is_done: impl Fn(&RemoteDesktop) -> bool) {
        while !is_done(&self.remote) {
            self.woke.recv_timeout(PATIENCE).expect("nothing happened");
            self.remote.poll().unwrap();
        }
    }

    fn type_note(&mut self, text: &str) {
        let payload = json!({ "value": text });
        self.remote.send(Message::new(Actor::Human, "notes", "body", payload)).unwrap();
    }
}

fn note(remote: &RemoteDesktop) -> &str {
    match remote.desktop().windows[0].find("body") {
        Some(UiNode::Input { value, .. }) => value,
        other => panic!("no note, but {other:?}"),
    }
}

#[test]
fn an_editor_types_into_a_shared_desktop_and_a_viewer_only_watches() {
    for address in ["127.0.0.1:0", "quic://127.0.0.1:0"] {
        let computer = Computer::new();
        let mut host = Pipes::open(computer.salmos(&["--server", address]));
        host.read();
        let (to_watch, to_use) = (host.read(), host.read());
        let mut viewer = Guest::join(&to_watch, "vera");
        let mut editor = Guest::join(&to_use, "eddy");

        // The host reads packets in order, so once it told where vera is, it has read her text too.
        viewer.type_note("vera was here");
        viewer.remote.look_at(Some("notes".into())).unwrap();
        editor.wait_until(|remote| remote.people().contains_key("vera"));
        assert!(note(&editor.remote).contains("This is your desktop."));

        editor.type_note("eddy was here");
        viewer.wait_until(|remote| note(remote) == "eddy was here");
        host.write("events");
        host.write("quit");
        let printed: Vec<_> = host.stdout.by_ref().map_while(Result::ok).collect();
        assert!(printed.contains(&"vera is here".to_string()), "{printed:?}");
        assert!(printed.iter().any(|line| line.contains("remote:eddy -> notes: body")));
        assert!(!printed.iter().any(|line| line.contains("vera was here")));
    }
}

#[test]
fn the_apps_that_come_with_it_show_everything_when_they_open() {
    let (computer, check) = (Computer::new(), fit_check());
    for app in ["notes", "todo", "calculator", "showcase"] {
        let printed = computer.run_ok(&[], &[&format!("open {app}"), "json"]);
        let json = &printed[printed.find("\n{").unwrap()..];
        let desktop: Desktop = serde_json::from_str(json).unwrap();
        let window = desktop.windows.last().unwrap();
        assert!(window.id().unwrap().starts_with(app));
        assert_eq!(check(window), [""; 0], "{app}");
    }
}

/// Lists may have none, because their rows say enough.
#[test]
fn a_screen_reader_gets_a_name_for_everything_that_can_be_used() {
    let apps = "calculator code notes poll sheets showcase todo write files viewer browser mail chat \
                terminal drawer agents activity history usage settings bin people";
    let mut commands = Vec::new();
    for app in apps.split_whitespace() {
        commands.extend([format!("open {app}"), "hear".into()]);
    }
    let commands: Vec<&str> = commands.iter().map(String::as_str).collect();
    let heard = Computer::new().run_ok(&[], &commands);
    let roles = "Button CheckBox ComboBox Image Link MultilineTextInput PasswordInput RadioButton Slider \
                 Tab TextInput";
    let mut nameless = Vec::new();
    for line in heard.lines() {
        let (role, rest) =
            line.trim_start_matches([' ', '>']).split_once(' ').unwrap_or((line.trim(), ""));
        if roles.split_whitespace().any(|it| it == role) && !rest.starts_with('"') {
            nameless.push(line);
        }
    }
    assert!(nameless.is_empty(), "{nameless:?}");
    assert!(heard.contains("Window \"People\""), "{heard}");
}
