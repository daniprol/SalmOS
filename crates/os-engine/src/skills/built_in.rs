//! The skills that SalmOS brings along. Like those of the person they are folders with a `SKILL.md`, but they only have
//! that one file. The person can switch them off, or write one with the same name, which then takes its place.

use os_core::tr;

/// The name and the text of each.
pub(super) const BUILT_IN: &[(&str, &str)] =
    &[("make-a-skill", include_str!("built_in/make-a-skill/SKILL.md"))];

/// The name for people, in their language.
pub(super) fn title(id: &str) -> Option<&'static str> {
    (id == "make-a-skill").then(|| tr("Make a skill"))
}
