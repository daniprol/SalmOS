//! From widget tree to pixels, without a display.
//!
//! ```text
//! Desktop ──► layout ──► ScreenLayout ──► draw ──► Sheet (window, PNG)
//!                             ├─────────► hit      (what is under the mouse?)
//!                             ├─────────► ascii    (for agents and tests)
//!                             ├─────────► fits     (what is cut off?)
//!                             └─────────► access   (for screen readers)
//! ```
//!
//! Drawing and the mouse use the same boxes, so what you see is what you click. One drawer
//! serves every theme: how a button or a window looks is in the crate `os_look`.

#[cfg(not(target_family = "wasm"))]
pub mod access;
pub mod agent_box;
pub mod draw;
pub mod events;
pub mod fits;
pub mod font;
pub mod headless;
pub mod hit;
pub mod icons;
pub mod layout;
#[cfg(not(target_family = "wasm"))]
pub mod print;
pub mod rect;
pub mod shared_themes;
mod themes;
pub mod view_state;
mod with_other;

mod ascii;
mod at_work;
mod card;
mod context_menu;
mod mode;
mod on_copy;
mod outline;
mod talk;
#[cfg(test)]
mod tests;

pub use draw::{Sheet, paint};
pub use fits::fit_check;
pub use headless::HeadlessRenderer;
pub use hit::{Hit, hit, hover, scroll_at, widget_at};
pub use layout::{ScreenLayout, layout_desktop, work_area};
pub use rect::Rect;
pub use shared_themes::theme_shelf;
pub use themes::Themes;
pub use view_state::{ViewState, WidgetKey};
