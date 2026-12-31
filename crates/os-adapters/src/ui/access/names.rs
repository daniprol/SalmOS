//! Words for what others see in a color, a picture or a place.

use os_core::ui::Stage;
use os_core::{DiffKind, IconName, Tone, tr};
use os_look::widgets::Act;

use crate::ui::icons::icon_name;

/// `None` for a color that says nothing.
pub fn tone_words(tone: Tone) -> Option<&'static str> {
    match tone {
        Tone::Neutral => None,
        Tone::Good => Some(tr("tone|good")),
        Tone::Warning => Some(tr("tone|warning")),
        Tone::Bad => Some(tr("tone|bad")),
    }
}

pub fn stage_words(stage: Stage) -> &'static str {
    match stage {
        Stage::Waiting => tr("stage|waiting"),
        Stage::Working => tr("stage|working"),
        Stage::Paused => tr("stage|paused"),
        Stage::Asking => tr("stage|asks you"),
        Stage::Done => tr("stage|done"),
        Stage::Stopped => tr("stage|stopped"),
        Stage::Failed => tr("stage|failed"),
    }
}

/// `None` for lines that stay as they are.
pub fn change_words(kind: DiffKind) -> Option<&'static str> {
    match kind {
        DiffKind::Added => Some(tr("line|new")),
        DiffKind::Removed => Some(tr("line|gone")),
        _ => None,
    }
}

pub fn title_button(action: Act) -> &'static str {
    match action {
        Act::Minimize => tr("Minimize"),
        Act::Zoom => tr("Maximize"),
        Act::Close => tr("Close"),
    }
}

/// The name of a button that has neither a label nor a tip. An app shouldn't have any, so this is only the
/// name of its picture, in English.
pub fn picture_name(icon: Option<IconName>) -> String {
    icon.map(icon_name).unwrap_or_default().replace(['_', '-'], " ")
}

/// Joins what there is, with a comma between two parts.
pub fn joined<'a>(parts: impl IntoIterator<Item = Option<&'a str>>) -> String {
    let parts = parts.into_iter().flatten().map(str::trim).filter(|part| !part.is_empty());
    parts.collect::<Vec<_>>().join(", ")
}

/// Pictures that say something that no text beside them says.
pub fn picture_words(icon: IconName) -> Option<&'static str> {
    match icon {
        IconName::Folder => Some(tr("Folder")),
        IconName::Star => Some(tr("picture|with a star")),
        IconName::Attach => Some(tr("picture|with a file")),
        IconName::Reply | IconName::ReplyAll => Some(tr("picture|answered")),
        IconName::Warning => Some(tr("tone|warning")),
        IconName::Check => Some(tr("stage|done")),
        _ => None,
    }
}

/// For an entry that nobody has read yet, and for one that is marked.
pub fn news_words(is_new: bool, is_marked: bool) -> (Option<&'static str>, Option<&'static str>) {
    (is_new.then(|| tr("entry|new")), is_marked.then(|| tr("entry|marked")))
}
