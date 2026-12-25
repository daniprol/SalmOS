//! What a terminal shows of a program: colors, the cursor, and the size that programs ask for.

use serde::{Deserialize, Serialize};

/// A part of a line in the colors that a program chose. Everything else has the theme's colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ink {
    /// Letters, from the start of the line. `to` is the first one after it.
    pub from: usize,
    pub to: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<InkColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground: Option<InkColor>,
    /// The letters and the ground swap their colors.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inverse: bool,
}

impl Ink {
    /// Whether it also shows where there is no letter.
    pub fn has_ground(&self) -> bool {
        self.ground.is_some() || self.inverse
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InkColor {
    /// One of the 16 colors that every terminal has. The theme decides how they look: black, red,
    /// green, yellow, blue, magenta, cyan, white, and then the same in bright.
    Named(u8),
    /// 0x00RRGGBB
    Rgb(u32),
}

/// A place in the lines of a terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cursor {
    pub line: usize,
    /// Letters, from the start of the line. It can be after the last one.
    pub letter: usize,
}

/// How a shell command runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShellMode {
    /// Without input, and for at most 30 seconds.
    ///
    /// `=> shell_done { command, stdout, stderr, code, stopped }`
    #[default]
    Quick,
    /// The same, until it ends or a person stops it.
    Piped,
    /// In a terminal of this size, with live output. The person's keys go to it with `os.type`,
    /// and it runs until it ends or a person stops it.
    ///
    /// `=> shell_output { lines, cursor, full_screen }` again and again, and at the end
    /// `shell_done { command, lines, code, stopped, seconds? }`. There is no time for a program that the
    /// person typed into, because it was mostly theirs.
    Terminal { cols: u16, rows: u16 },
}
