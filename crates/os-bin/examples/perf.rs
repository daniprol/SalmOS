//! Trial, not for main: where the time of one frame goes, for real cases at real sizes.
use std::path::Path;
use std::time::{Duration, Instant};

use os_adapters::store_sqlite::SqliteEventStore;
use os_adapters::ui::events::Input;
use os_adapters::ui::{HeadlessRenderer, Sheet, Themes, layout_desktop, paint, work_area};
use os_core::{Actor, Display, Message, Rect as Area, Renderer};
use os_engine::registry::Registry;
use os_engine::runtime::{Runtime, RuntimeConfig};
use serde_json::{Value, json};

const APPS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps");

struct Stage {
    os: Runtime,
    screen: HeadlessRenderer,
    sheet: Sheet,
    target: Vec<u32>,
    room: (i32, i32),
}

/// input, loop, views, layout, record, raster, present
type Times = [f64; 7];

fn tries(what: &str) -> bool {
    std::env::var("TRY").is_ok_and(|it| it.contains(what))
}

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1e3
}

impl Stage {
    fn new(pixels: (u32, u32), scale: u16, theme: Option<&str>) -> Stage {
        let dir = Path::new("/tmp/perfdata");
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir.join("workspace/notes")).unwrap();
        let ws = dir.join("workspace");
        std::fs::write(
            ws.join("notes/day.txt"),
            "The quick brown fox jumps over the lazy dog.\n".repeat(40),
        )
        .unwrap();
        let code = include_str!("../../os-engine/src/runtime.rs").repeat(4);
        std::fs::write(ws.join("main.rs"), code).unwrap();
        let rows: String = (0..5000)
            .map(|r| (0..12).map(|c| format!("{}", r * 7 + c)).collect::<Vec<_>>().join(",") + "\n")
            .collect();
        std::fs::write(ws.join("data.csv"), rows).unwrap();
        let mut registry = Registry::new();
        for (info, make) in
            os_engine::lua::find_apps(Path::new(&std::env::var("APPS").unwrap_or(APPS.into()))).0
        {
            registry.add(info, make, false);
        }
        os_engine::apps::add_built_in(&mut registry);
        let store = Box::new(SqliteEventStore::open(&dir.join("db")).unwrap());
        let mut config = RuntimeConfig::bare(dir, store, registry);
        config.themes = Themes::built_in()
            .all()
            .iter()
            .map(|it| (it.id.to_string(), it.name.to_string()))
            .collect();
        let mut os = Runtime::new(config).unwrap();
        let themes = Themes::built_in();
        if let Some(theme) = theme {
            os.act(Message::new(Actor::Human, "desktop", "os.theme", json!({ "id": theme })));
        }
        let display = Display::new(pixels, pixels, scale, None);
        os.set_display(display);
        let (w, h) = display.room();
        let area = work_area(&themes.in_sizes(os.theme(), os.sizes()), w, h);
        os.set_area(Area { x: area.x, y: area.y, w: area.w, h: area.h });
        let sheet = Sheet::new(w, h, display.factor());
        let target = vec![0; (pixels.0 * pixels.1) as usize];
        Stage { os, screen: HeadlessRenderer::new(themes, display), sheet, target, room: (w, h) }
    }

    fn send(&mut self, window: &str, kind: &str, payload: Value) {
        self.os.act(Message::new(Actor::Human, window, kind, payload));
        self.os.run_until_idle(Duration::from_secs(5));
        let desktop = self.os.desktop();
        self.screen.render(&desktop).unwrap();
    }

    fn open(&mut self, app: &str, file: Option<&str>, place: [i32; 4]) {
        let payload = match file {
            Some(path) => {
                json!({ "app": app, "message": { "msg_type": "open_file", "payload": { "path": path } } })
            }
            None => json!({ "app": app }),
        };
        self.send("desktop", "os.open", payload);
        let id = self.front();
        let [x, y, w, h] = place;
        self.send(&id, "os.resize", json!({ "w": w, "h": h }));
        self.send(&id, "os.move", json!({ "x": x, "y": y }));
    }

    fn front(&mut self) -> String {
        self.os.desktop().focused.unwrap_or_default()
    }

    /// The same way as in `window/screen.rs`: input, messages, views, picture, copy to the screen.
    fn step(&mut self, input: Option<Input>, draws: bool) -> Times {
        let mut t = Times::default();
        let start = Instant::now();
        let messages = input.map(|input| self.screen.quick_input(input)).unwrap_or_default();
        t[0] = ms(start);
        let start = Instant::now();
        let has_news = !messages.is_empty();
        messages.into_iter().for_each(|message| self.os.act(message));
        t[1] = ms(start);
        if has_news {
            let start = Instant::now();
            let desktop = self.os.desktop();
            t[2] = ms(start);
            self.screen.render(&desktop).unwrap();
        }
        if draws {
            self.draw(&mut t);
        }
        t
    }

    fn draw(&mut self, t: &mut Times) {
        let desktop = self.screen.desktop().clone();
        let start = Instant::now();
        let desktop = self.screen.controller.follow(&desktop, 0);
        let theme = self.screen.themes.of(&desktop);
        std::hint::black_box(layout_desktop(
            &desktop,
            &theme,
            &self.screen.controller.view,
            self.room.0,
            self.room.1,
        ));
        t[3] = ms(start);
        let start = Instant::now();
        self.sheet.canvas.spent = [0.0; 2];
        paint(&desktop, &self.screen.themes, &self.screen.controller.view, &mut self.sheet);
        let all = ms(start);
        let [flush, render] = self.sheet.canvas.spent;
        t[4] = (all - t[3] - flush - render).max(0.0);
        t[5] = flush + render;
        let start = Instant::now();
        let row = self.sheet.row();
        let parts = if tries("changed") {
            self.sheet.canvas.changed_parts()
        } else {
            vec![[0, 0, row, usize::MAX]]
        };
        let is_quick = tries("copy");
        let pixels = self.sheet.pixels().as_chunks::<4>().0;
        for [left, top, right, bottom] in parts {
            let lines = pixels.chunks_exact(row).zip(self.target.chunks_mut(row));
            for (line, target) in lines.skip(top).take(bottom - top) {
                for (color, target) in line[left..right].iter().zip(&mut target[left..right]) {
                    *target = if is_quick {
                        u32::from_be_bytes(*color) >> 8
                    } else {
                        u32::from_be_bytes([0, color[0], color[1], color[2]])
                    };
                }
            }
        }
        std::hint::black_box(&self.target);
        t[6] = ms(start);
    }

    fn click(&mut self, x: i32, y: i32) {
        self.step(Some(Input::MouseDown { x, y, mods: Default::default() }), false);
        self.step(Some(Input::MouseUp { x, y }), false);
    }
}

fn median(all: &[Times]) -> Times {
    std::array::from_fn(|n| {
        let mut one: Vec<f64> = all.iter().map(|t| t[n]).collect();
        one.sort_by(f64::total_cmp);
        one[one.len() / 2]
    })
}

fn show(what: &str, all: Vec<Times>) {
    let [a, b, c, d, e, f, g] = median(&all);
    let sum = a + b + c + d + e + f + g;
    println!("{what:34} {a:6.2} {b:6.2} {c:6.2} {d:6.2} {e:6.2} {f:6.2} {g:6.2} | {sum:6.1} ms");
}

fn daily(stage: &mut Stage) -> String {
    stage.open("todo", None, [40, 60, 380, 420]);
    stage.open("files", None, [700, 40, 520, 400]);
    stage.open("calculator", None, [820, 300, 300, 340]);
    stage.open("notes", Some("notes/day.txt"), [260, 120, 640, 460]);
    stage.front()
}

fn cases(name: &str, pixels: (u32, u32), scale: u16, theme: Option<&str>) {
    println!("\n== {name}{}", theme.map(|it| format!(", {it}")).unwrap_or_default());
    println!(
        "{:34} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6}",
        "", "input", "loop", "views", "layout", "record", "raster", "copy"
    );
    let mut s = Stage::new(pixels, scale, theme);
    show("empty desktop, one frame", (0..15).map(|_| s.step(None, true)).collect());
    let notes = daily(&mut s);
    let _ = std::fs::write(format!("/tmp/daily-{}.png", pixels.0), s.screen.png(1.0).unwrap());
    show("4 windows, one frame", (0..15).map(|_| s.step(None, true)).collect());
    show(
        "mouse moves, nothing changes",
        (0..15).map(|n| s.step(Some(Input::MouseMove { x: 500 + n, y: 400 }), false)).collect(),
    );
    let (x, y) = s.screen.place_of(&notes, "body").or_else(|| Some((560, 380))).unwrap();
    s.click(x, y);
    show("a key in Notes", (0..15).map(|_| s.step(Some(Input::Text("x".into())), true)).collect());
    // The title of Notes.
    let (tx, ty) = (260 + 250, 120 + 14);
    s.step(Some(Input::MouseDown { x: tx, y: ty, mods: Default::default() }), false);
    show(
        "drag a window, one step",
        (0..15)
            .map(|n| s.step(Some(Input::MouseMove { x: tx - n * 4, y: ty + n * 3 }), true))
            .collect(),
    );
    s.step(Some(Input::MouseUp { x: tx, y: ty }), false);
    let mut ticks = vec![];
    for _ in 0..15 {
        let start = Instant::now();
        s.os.tick();
        let mut t = Times::default();
        t[1] = ms(start);
        ticks.push(t);
    }
    show("a tick, nothing happens", ticks);
    let start = Instant::now();
    s.send("desktop", "os.open", json!({ "app": "settings" }));
    let mut t = Times::default();
    t[1] = ms(start);
    s.draw(&mut t);
    show("open Settings (once)", vec![t]);

    let mut s = Stage::new(pixels, scale, theme);
    let (w, h) = s.room;
    s.open("code", Some("main.rs"), [0, 0, w, h - 60]);
    let _ = std::fs::write(format!("/tmp/code-{}.png", pixels.0), s.screen.png(1.0).unwrap());
    s.click(w / 2, h / 2);
    show("Code full, one frame", (0..15).map(|_| s.step(None, true)).collect());
    show(
        "Code full, a wheel step",
        (0..15).map(|_| s.step(Some(Input::Wheel { dy: 60 }), true)).collect(),
    );
    show(
        "Code full, a key",
        (0..15).map(|_| s.step(Some(Input::Text("x".into())), true)).collect(),
    );

    let mut s = Stage::new(pixels, scale, theme);
    s.open("sheets", Some("data.csv"), [0, 0, w, h - 60]);
    let _ = std::fs::write(format!("/tmp/sheets-{}.png", pixels.0), s.screen.png(1.0).unwrap());
    s.click(w / 2, h / 2);
    show(
        "Sheets full, a wheel step",
        (0..15).map(|_| s.step(Some(Input::Wheel { dy: 60 }), true)).collect(),
    );
}

/// Whether drawing only what changed gives the same pixels as drawing everything.
fn check(theme: &str, scale: u16) {
    let pixels = (1280 * u32::from(scale) / 100, 720 * u32::from(scale) / 100);
    let mut s = Stage::new(pixels, scale, Some(theme));
    daily(&mut s);
    let mut seed = 7u32;
    let mut next = |most: i32| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as i32 % most
    };
    let (mut worst, mut wrong, mut frames, mut share) = (0, 0, 0, 0.0);
    let mut fresh = Sheet::new(s.room.0, s.room.1, f32::from(scale) / 100.0);
    for n in 0..120 {
        let (x, y) = (next(s.room.0), next(s.room.1));
        let input = match next(8) {
            0 | 1 => Input::MouseMove { x, y },
            2 => Input::MouseDown { x, y, mods: Default::default() },
            3 | 4 => Input::MouseUp { x, y },
            5 => Input::Text("w".into()),
            6 => Input::RightClick { x, y },
            _ => Input::Wheel { dy: next(200) - 100 },
        };
        s.step(Some(input), true);
        if n % 30 == 29 {
            let _ = s.os.tick();
        }
        let row = s.sheet.row();
        let all = (row * s.sheet.pixels().len() / 4 / row) as f64;
        share += s
            .sheet
            .canvas
            .changed_parts()
            .iter()
            .map(|p| ((p[2] - p[0]) * (p[3] - p[1])) as f64)
            .sum::<f64>()
            / all;
        let desktop = s.screen.desktop().clone();
        let desktop = s.screen.controller.follow(&desktop, 0);
        fresh.forget();
        paint(&desktop, &s.screen.themes, &s.screen.controller.view, &mut fresh);
        let far =
            s.sheet.pixels().iter().zip(fresh.pixels()).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        frames += 1;
        wrong += usize::from(far > 0);
        if far > worst {
            worst = far;
            let _ = std::fs::write(
                format!("/tmp/wrong-{theme}-{scale}-a.png"),
                s.sheet.to_png().unwrap(),
            );
            let _ = std::fs::write(
                format!("/tmp/wrong-{theme}-{scale}-b.png"),
                fresh.to_png().unwrap(),
            );
        }
    }
    println!(
        "{theme:14} {scale}%  frames {frames}, different {wrong}, by at most {worst} of 255, share drawn {:.0}%",
        share / 1.2
    );
}

fn main() {
    let theme = std::env::args().nth(1);
    if theme.as_deref() == Some("check") {
        for theme in Themes::built_in().all() {
            for scale in [100, 125] {
                check(&theme.id, scale);
            }
        }
        return;
    }
    if theme.as_deref() == Some("more") {
        println!(
            "{:34} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6}",
            "", "input", "loop", "views", "layout", "record", "raster", "copy"
        );
        let mut s = Stage::new((1920, 1080), 100, None);
        s.open("earth", None, [100, 40, 900, 700]);
        let earth = s.front();
        let ids: Vec<String> = s
            .screen
            .tree()
            .split_whitespace()
            .filter(|it| it.contains("east") || it.contains("right"))
            .map(String::from)
            .collect();
        let _ = std::fs::write("/tmp/earth.png", s.screen.png(1.0).unwrap());
        println!(
            "earth {earth} {ids:?}\n{}",
            s.screen.tree().lines().take(40).collect::<Vec<_>>().join("\n")
        );
        let kind = std::env::args().nth(2).unwrap_or("east".into());
        let turn = |s: &mut Stage| {
            let mut t = Times::default();
            let start = Instant::now();
            s.os.act(Message::new(Actor::Human, "earth", &*kind, json!({})));
            t[1] = ms(start);
            let start = Instant::now();
            let desktop = s.os.desktop();
            t[2] = ms(start);
            s.screen.render(&desktop).unwrap();
            s.draw(&mut t);
            t
        };
        show("Earth (WebAssembly) turns", (0..9).map(|_| turn(&mut s)).collect());
        let mut s = Stage::new((1920, 1080), 100, None);
        let notes = daily(&mut s);
        let (x, y) = s.screen.place_of(&notes, "body").unwrap_or((560, 380));
        s.click(x, y);
        show(
            "a key, short history",
            (0..15).map(|_| s.step(Some(Input::Text("x".into())), true)).collect(),
        );
        let todo =
            s.os.desktop()
                .windows
                .iter()
                .filter_map(|it| it.id().map(String::from))
                .find(|it| it.starts_with("calc"))
                .unwrap();
        for n in 0..990 {
            s.os.act(Message::new(
                Actor::Human,
                &*todo,
                if n % 3 == 0 { "clear" } else { "digit" },
                json!({ "arg": (n % 9 + 1).to_string() }),
            ));
        }
        let desktop = s.os.desktop();
        s.screen.render(&desktop).unwrap();
        s.click(x, y);
        println!("events {}, changes {}", s.os.events().count(), s.os.system_info().changes.len());
        show(
            "a key, after 1000 steps",
            (0..15).map(|_| s.step(Some(Input::Text("x".into())), true)).collect(),
        );
        s.open("code", Some("main.rs"), [0, 0, 900, 700]);
        s.open("sheets", Some("data.csv"), [0, 0, 900, 700]);
        s.open("notes", Some("notes/day.txt"), [260, 120, 640, 460]);
        s.click(x, y);
        show(
            "the same with Code and Sheets",
            (0..15).map(|_| s.step(Some(Input::Text("x".into())), true)).collect(),
        );
        return;
    }
    if theme.as_deref() == Some("themes") {
        for theme in Themes::built_in().all() {
            let mut s = Stage::new((1920, 1080), 100, Some(&theme.id));
            daily(&mut s);
            show(&theme.id, (0..9).map(|_| s.step(None, true)).collect());
        }
        return;
    }
    let theme = theme.as_deref();
    cases("1280x720 at 100%", (1280, 720), 100, theme);
    cases("1920x1080 at 100%", (1920, 1080), 100, theme);
    cases("2560x1440 at 125%", (2560, 1440), 125, theme);
    cases("3840x2160 at 200%", (3840, 2160), 200, theme);
}
