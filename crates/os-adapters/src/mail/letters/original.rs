//! A letter as its sender designed it: a web page without anything that could run or tell somebody that it
//! was read, for a browser that draws it.

use os_core::OsError;
use os_core::mail::OriginalLink;
use os_core::picture::Picture;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct OriginalPage {
    pub html: String,
    pub links: Vec<OriginalLink>,
}

/// `None` when the letter is only text. Without `pictures` the page loads nothing from the network.
pub fn original_page(_raw: &[u8], _pictures: bool) -> Option<OriginalPage> {
    None
}

/// Draws a page, `width` pixels wide, with the browser of this computer.
pub fn draw(
    _program: Option<&std::path::Path>,
    _page: &OriginalPage,
    _width: u32,
    _pictures: bool,
) -> Result<Picture, OsError> {
    Err(OsError::Web("not yet".into()))
}
