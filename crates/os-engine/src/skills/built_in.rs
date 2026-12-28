//! The skills that SalmOS brings along. Like those of the person they are folders with a `SKILL.md`, but they only have
//! that one file. The person can switch them off, or write one with the same name, which then takes its place. Each costs
//! a line in every request, so one is only here when an eval shows that it helps.

use os_core::tr;

/// The name and the text of each.
pub(super) const BUILT_IN: &[(&str, &str)] = &[
    ("make-a-skill", include_str!("built_in/make-a-skill/SKILL.md")),
    ("weekly-review", include_str!("built_in/weekly-review/SKILL.md")),
];

/// The name for people, in their language.
pub(super) fn title(id: &str) -> Option<&'static str> {
    Some(match id {
        "make-a-skill" => tr("Make a skill"),
        "weekly-review" => tr("Weekly review"),
        _ => return None,
    })
}
