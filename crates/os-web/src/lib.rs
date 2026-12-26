//! SalmOS in a web browser, as a demo: the real engine, apps, themes and drawing, with answers of an
//! agent that were recorded.
//!
//! - [`scenes`]: the examples that a visitor can choose, each with its request and its answer.
//! - [`brain`]: gives the recorded answers, and says so when it has none.
//! - [`start`]: brings the OS up with files that exist only in the memory of the page.
//! - [`typist`]: types the request of an example, so that the visitor sees where it goes.
//! - [`screen`]: from what the visitor does to a new picture.
//! - [`page`]: the way to the page around it, which is in the folder `page`.
//!
//! All of it but the main loop runs outside of a browser too, so the usual tests cover it.

pub mod brain;
pub mod page;
pub mod scenes;
pub mod screen;
pub mod start;
pub mod typist;
