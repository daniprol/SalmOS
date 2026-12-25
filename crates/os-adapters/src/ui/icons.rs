//! The names of icons: in the outline of the screen, and in `os-look`.

use os_core::IconName;

/// As apps write it.
pub fn icon_name(name: IconName) -> &'static str {
    match name {
        IconName::Folder => "folder",
        IconName::File => "file",
        IconName::Notes => "notes",
        IconName::Terminal => "terminal",
        IconName::Globe => "globe",
        IconName::Gear => "gear",
        IconName::Trash => "trash",
        IconName::Computer => "computer",
        IconName::Agent => "agent",
        IconName::Info => "info",
        IconName::Warning => "warning",
        IconName::Question => "question",
        IconName::Calculator => "calculator",
        IconName::Todo => "todo",
        IconName::Clock => "clock",
        IconName::Plus => "plus",
        IconName::Up => "up",
        IconName::Undo => "undo",
        IconName::Redo => "redo",
        IconName::Target => "target",
        IconName::Stop => "stop",
        IconName::Close => "close",
        IconName::Back => "back",
        IconName::Forward => "forward",
        IconName::Reload => "reload",
        IconName::Home => "home",
        IconName::Star => "star",
        IconName::Search => "search",
        IconName::Save => "save",
        IconName::Pencil => "pencil",
        IconName::Check => "check",
        IconName::Copy => "copy",
        IconName::Menu => "menu",
        IconName::Picture => "picture",
        IconName::Shapes => "shapes",
        IconName::Palette => "palette",
        IconName::Bell => "bell",
        IconName::Lock => "lock",
        IconName::Play => "play",
        IconName::Pause => "pause",
        IconName::Sun => "sun",
        IconName::Moon => "moon",
    }
}

/// The icon made of lines, for buttons.
pub fn sign(name: IconName) -> &'static str {
    match name {
        IconName::Folder => "folder",
        IconName::File => "file-text",
        IconName::Notes => "notebook-pen",
        IconName::Terminal => "square-terminal",
        IconName::Globe => "globe",
        IconName::Gear => "settings",
        IconName::Trash => "trash-2",
        IconName::Computer => "monitor",
        IconName::Agent => "sparkles",
        IconName::Info => "info",
        IconName::Warning => "triangle-alert",
        IconName::Question => "circle-help",
        IconName::Calculator => "calculator",
        IconName::Todo => "list-checks",
        IconName::Clock => "history",
        IconName::Plus => "plus",
        IconName::Up => "arrow-up",
        IconName::Undo => "undo-2",
        IconName::Redo => "redo-2",
        IconName::Target => "crosshair",
        IconName::Stop => "square",
        IconName::Close => "x",
        IconName::Back => "arrow-left",
        IconName::Forward => "arrow-right",
        IconName::Reload => "rotate-cw",
        IconName::Home => "house",
        IconName::Star => "star",
        IconName::Search => "search",
        IconName::Save => "save",
        IconName::Pencil => "pencil",
        IconName::Check => "check",
        IconName::Copy => "copy",
        IconName::Menu => "menu",
        IconName::Picture => "image",
        IconName::Shapes => "shapes",
        IconName::Palette => "palette",
        IconName::Bell => "bell",
        IconName::Lock => "lock",
        IconName::Play => "play",
        IconName::Pause => "pause",
        IconName::Sun => "sun",
        IconName::Moon => "moon",
    }
}

/// The picture with colors, in rows. The names without one give their lines.
pub fn picture(name: IconName) -> &'static str {
    match name {
        IconName::Folder => "folder",
        IconName::File => "document",
        IconName::Notes => "notes",
        IconName::Terminal => "terminal",
        IconName::Globe => "browser",
        IconName::Gear => "settings",
        IconName::Trash => "trash",
        IconName::Agent => "salmon",
        IconName::Info => "info",
        IconName::Warning => "warning",
        IconName::Calculator => "calculator",
        IconName::Todo => "todo",
        IconName::Clock => "history",
        IconName::Picture => "picture",
        IconName::Shapes => "showcase",
        IconName::Computer
        | IconName::Question
        | IconName::Plus
        | IconName::Up
        | IconName::Undo
        | IconName::Redo
        | IconName::Target
        | IconName::Stop
        | IconName::Close
        | IconName::Back
        | IconName::Forward
        | IconName::Reload
        | IconName::Home
        | IconName::Star
        | IconName::Search
        | IconName::Save
        | IconName::Pencil
        | IconName::Check
        | IconName::Copy
        | IconName::Menu
        | IconName::Palette
        | IconName::Bell
        | IconName::Lock
        | IconName::Play
        | IconName::Pause
        | IconName::Sun
        | IconName::Moon => sign(name),
    }
}

/// The picture of an app. The one with folders is the app Files.
pub fn app_picture(name: IconName) -> &'static str {
    if name == IconName::Folder { "files" } else { picture(name) }
}
