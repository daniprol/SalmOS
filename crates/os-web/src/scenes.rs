//! The examples of the demo. Claude Haiku gave these answers in real runs of SalmOS on 2026-12-25,
//! and they are the first ones that it gave. The files that they are about were made up.

use serde_json::{Value, json};

/// What is in the visitor's folder at the start: path and text.
pub const FILES: [(&str, &str); 7] = [
    ("notes/Welcome.txt", include_str!("../files/notes/Welcome.txt")),
    ("notes/Lisbon trip.txt", include_str!("../files/notes/Lisbon trip.txt")),
    ("notes/Pancakes.txt", include_str!("../files/notes/Pancakes.txt")),
    ("notes/Running.txt", include_str!("../files/notes/Running.txt")),
    ("notes/Biology.txt", include_str!("../files/notes/Biology.txt")),
    ("notes/Italian words.txt", include_str!("../files/notes/Italian words.txt")),
    ("todo.txt", include_str!("../files/todo.txt")),
];

pub struct Scene {
    pub id: &'static str,
    /// On the button of the page.
    pub title: &'static str,
    pub theme: &'static str,
    /// The app in front, and the note that it shows.
    pub app: &'static str,
    pub note: Option<&'static str>,
    /// Other apps, behind it.
    pub behind: &'static [&'static str],
    /// The place and size of the app in front: x, y, w, h.
    pub place: (i32, i32, i32, i32),
    /// The request is about the whole desktop, and not about the app in front.
    pub about_desktop: bool,
    pub request: &'static str,
    /// The tool calls of the answer, as JSON.
    pub answer: &'static str,
}

pub const SCENES: [Scene; 6] = [
    Scene {
        id: "split",
        title: "Split trip costs",
        theme: "macos",
        app: "notes",
        note: Some("Lisbon trip"),
        behind: &[],
        place: (390, 32, 500, 404),
        about_desktop: false,
        request: "This is what each of us paid on the trip. Under the note, show who owes whom, and keep \
                  it right while I type.",
        answer: include_str!("../answers/split.json"),
    },
    Scene {
        id: "recipe",
        title: "Cook for more",
        theme: "material",
        app: "notes",
        note: Some("Pancakes"),
        behind: &[],
        place: (390, 24, 500, 560),
        about_desktop: false,
        request: "Let me choose how many people are coming, and show me the amounts for that many.",
        answer: include_str!("../answers/recipe.json"),
    },
    Scene {
        id: "shop",
        title: "Shop on a budget",
        theme: "pop",
        app: "todo",
        note: None,
        behind: &[],
        place: (430, 32, 420, 400),
        about_desktop: false,
        request: "This is my shopping list with prices, and I have 25 euros. As I tick things off, show \
                  me how much money is left.",
        answer: include_str!("../answers/shop.json"),
    },
    Scene {
        id: "quiz",
        title: "Quiz from notes",
        theme: "manga",
        app: "notes",
        note: Some("Italian words"),
        behind: &[],
        place: (390, 40, 500, 440),
        about_desktop: false,
        request: "Quiz me on these words: show one Italian word at a time, I type the English, and you \
                  keep my score.",
        answer: include_str!("../answers/quiz.json"),
    },
    Scene {
        id: "runs",
        title: "Chart my runs",
        theme: "kde",
        app: "notes",
        note: Some("Running"),
        behind: &[],
        place: (390, 24, 500, 560),
        about_desktop: false,
        request: "Draw my runs as a bar chart with one bar for each day, and mark the longest one.",
        answer: include_str!("../answers/runs.json"),
    },
    Scene {
        id: "study",
        title: "Tidy desk to study",
        theme: "win95",
        app: "notes",
        note: Some("Biology"),
        behind: &["calculator", "todo"],
        place: (320, 60, 640, 440),
        about_desktop: true,
        request: "Set up my desk for studying: my notes on the left, and right next to them a 25 minute \
                  timer that I can start. Put the rest away, and make it all look like Windows XP.",
        answer: include_str!("../answers/study.json"),
    },
];

pub fn find(id: &str) -> Option<&'static Scene> {
    SCENES.iter().find(|scene| scene.id == id)
}

/// For the buttons of the page.
pub fn titles() -> Value {
    SCENES.iter().map(|scene| json!({ "id": scene.id, "title": scene.title })).collect()
}
