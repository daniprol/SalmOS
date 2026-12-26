//! Says in words what a person could not see or reach in a window. Whoever writes an app without
//! looking at it, such as a model, learns from this what to change.
//!
//! It walks through the boxes that the layout made, so it has no size rules of its own.
//!
//! - [`walk`]: goes from the window to each widget, and knows how much room there is.
//! - [`widget`]: what is wrong with one widget.
//! - [`sentences`]: the same for people, with a reason and what helps.

mod sentences;
mod walk;
mod widget;

use std::sync::Arc;

use os_core::{Desktop, FitCheck, UiNode};
use os_look::Theme;

use self::sentences::sentences;
use self::walk::walk;
use super::layout::{layout_desktop, work_area};
use super::themes::Themes;
use super::view_state::ViewState;

/// The one that people see first, and one with very different letters.
const THEMES: [&str; 2] = ["shadcn", "win95"];
const SCREEN: (i32, i32) = (1280, 720);
/// For a window that does not say how large it is.
const WINDOW: (i32, i32) = (480, 340);
/// The desktop opens no window that is smaller.
const LEAST_WINDOW: (i32, i32) = (200, 120);

/// Checks how a window looks when it opens on a desktop of the usual size. The `w` and `h` of the
/// window are its size, when they are more than 0.
pub fn fit_check() -> FitCheck {
    let known = Themes::built_in();
    let themes: Vec<Theme> =
        THEMES.iter().filter_map(|id| known.get(id).map(|theme| (*theme).clone())).collect();
    Arc::new(move |view| check(view, &themes))
}

/// What is wrong in the first theme, and then what is wrong only in one of the others.
fn check(view: &UiNode, themes: &[Theme]) -> Vec<String> {
    let desktop = Desktop { windows: vec![view.clone()], ..Desktop::default() };
    let mut known: Vec<Finding> = Vec::new();
    let mut all = Vec::new();
    for (index, theme) in themes.iter().enumerate() {
        let mut found = find(&desktop, theme);
        found.retain(|new| !known.iter().any(|old| old.is_about_the_same(new)));
        let place =
            if index > 0 { format!("in the theme {}, ", theme.name) } else { String::new() };
        all.extend(sentences(&found).into_iter().map(|sentence| format!("{place}{sentence}")));
        known.extend(found);
    }
    all
}

/// Opens the window in a theme, and looks at what the person would see.
fn find(desktop: &Desktop, theme: &Theme) -> Vec<Finding> {
    let mut desktop = desktop.clone();
    let Some(UiNode::Window { x, y, w, h, .. }) = desktop.windows.first_mut() else {
        return Vec::new();
    };
    let area = work_area(theme, SCREEN.0, SCREEN.1);
    let size = |wanted: i32, usual, least, most| {
        if wanted > 0 { wanted.max(least).min(most) } else { usual }
    };
    (*x, *y) = (area.x, area.y);
    *w = size(*w, WINDOW.0, LEAST_WINDOW.0, area.w);
    *h = size(*h, WINDOW.1, LEAST_WINDOW.1, area.h);

    let layout = layout_desktop(&desktop, theme, &ViewState::default(), SCREEN.0, SCREEN.1);
    let boxes = layout.windows.iter().flatten();
    desktop.windows.iter().flat_map(|window| walk(window, boxes.clone(), theme)).collect()
}

/// A widget that can't be used as it should.
#[derive(Debug, Clone, PartialEq)]
struct Finding {
    /// Such as `the button "Delete"`.
    who: String,
    fault: Fault,
    why: Why,
}

impl Finding {
    /// One sentence about a row is enough, whatever is wrong with the widgets in it.
    fn is_about_the_same(&self, other: &Finding) -> bool {
        let row = |finding: &Finding| match finding.why {
            Why::Row { row, .. } => Some(row),
            _ => None,
        };
        self.who == other.who || row(self).is_some_and(|it| row(other) == Some(it))
    }
}

/// The worst one first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fault {
    /// It is not there at all.
    LeftOut,
    /// At the right edge of the window, or of the part that it is in.
    CutOff,
    /// Where nobody can scroll to.
    Below,
    /// It covers its neighbour, or its neighbour covers it.
    Over,
    /// The end of its text is missing.
    Short,
    /// Its words are broken into pieces.
    Broken,
    Thin,
}

/// What gives a widget its width, or its height when it is too far down.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Why {
    Window {
        w: i32,
    },
    Row {
        row: *const UiNode,
        needs: i32,
        has: i32,
        count: usize,
    },
    MenuBar {
        needs: i32,
        has: i32,
    },
    Tabs {
        needs: i32,
        has: i32,
    },
    Grid {
        cols: u16,
        cell_w: i32,
    },
    Side {
        w: i32,
    },
    Table {
        columns: usize,
        w: i32,
    },
    StatusLine {
        w: i32,
    },
    /// It is in a toolbar or a menu bar, which are one line high.
    Toolbar,
    /// Nothing scrolls there.
    Floor,
    /// The other side of its `SplitPane` got all the width.
    Beside,
}

/// What is known about the place of a widget.
#[derive(Clone, Copy)]
struct Spot {
    /// What is further right is on top of something else.
    right: i32,
    /// What is further down can't be reached. `None` inside of a `Scroll`.
    bottom: Option<i32>,
    /// Why there is not more width, and why not more height.
    wide: Why,
    high: Why,
}
