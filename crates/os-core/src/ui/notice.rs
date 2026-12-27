//! What an app tells the person while they look at something else, such as that a timer is over.

use serde::{Deserialize, Serialize};

use super::IconName;

/// The longest texts, in letters. The rest is cut off.
const MAX_TITLE: usize = 80;
const MAX_TEXT: usize = 200;

/// The OS shows it at the edge of the screen, and as a notification of the computer while SalmOS is not the
/// program in front. The name and the icon are always those of the app, so none can speak for another one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    /// The id of the window that it is from, and where a click leads.
    pub window: String,
    /// The name of the app.
    pub app: String,
    pub icon: IconName,
    /// One line.
    pub title: String,
    /// More about it, or empty.
    #[serde(default)]
    pub text: String,
    /// When the app said it, in milliseconds since 1970. Another time is another notice.
    pub at_ms: u64,
}

impl Notice {
    /// The words of an app, as one line each and not too long.
    pub fn words(title: &str, text: &str) -> (String, String) {
        (one_line(title, MAX_TITLE), one_line(text, MAX_TEXT))
    }
}

fn one_line(text: &str, most: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= most {
        return line;
    }
    line.chars().take(most - 1).chain(['…']).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_one_short_line() {
        let (title, text) = Notice::words(" Time \n for a\tbreak ", &"é".repeat(300));
        assert_eq!(title, "Time for a break");
        assert_eq!((text.chars().count(), text.chars().last()), (MAX_TEXT, Some('…')));
    }
}
