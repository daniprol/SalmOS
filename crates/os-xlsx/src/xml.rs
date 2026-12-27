//! [`os_office::xml`], with changes that can be refused for the reasons of Excel files.

pub use os_office::xml::*;

use crate::Refused;

/// Changes every element called `name`. `change` gives the new XML of one, or nothing to leave it.
pub fn replace(
    xml: &str,
    name: &str,
    change: impl FnMut(&Element) -> Result<Option<String>, Refused>,
) -> Result<String, Refused> {
    os_office::xml::replace(xml, name, change)
}
