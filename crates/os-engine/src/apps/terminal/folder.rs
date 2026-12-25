//! The folder that the terminal is in. Every command gets a shell of its own, so `cd` can't be a
//! shell command: the app remembers the folder and starts the next command there.

/// The workspace itself.
pub const ROOT: &str = ".";

/// `~/docs $`. The workspace is the person's home here.
pub fn prompt(folder: &str) -> String {
    if folder == ROOT { "~ $".into() } else { format!("~/{folder} $") }
}

/// Runs a command in a folder. When the folder is gone, nothing runs at all.
pub fn in_folder(command: &str, folder: &str) -> String {
    if folder == ROOT {
        return command.into();
    }
    let quoted = folder.replace('\'', r"'\''");
    format!("cd './{quoted}' || exit 1\n{command}")
}

/// Where a plain `cd` leads. `None` for everything else, also for `cd` as a part of a longer
/// command: the shell runs that, and it counts only until the command ends.
pub fn after_cd(command: &str, folder: &str) -> Option<String> {
    let rest = command.strip_prefix("cd")?;
    if !rest.is_empty() && !rest.starts_with(' ') {
        return None;
    }
    let rest = rest.trim();
    let quoted = ['\'', '"'].into_iter().find_map(|quote| {
        rest.strip_prefix(quote)?.strip_suffix(quote).filter(|name| !name.contains(quote))
    });
    let special = |c: char| c.is_whitespace() || "&;|<>()$`\\\"'*?[#".contains(c);
    let target = match quoted {
        Some(name) if !name.contains(['$', '`', '\\']) => name,
        None if !rest.contains(special) => rest,
        _ => return None,
    };
    if matches!(target, "" | "~") {
        return Some(ROOT.into());
    }
    // The OS explains why it refuses these.
    if target.starts_with('/') {
        return Some(target.into());
    }
    let mut parts: Vec<&str> = folder.split('/').filter(|part| *part != ROOT).collect();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.pop().is_none() => return Some("..".into()),
            ".." => {}
            name => parts.push(name),
        }
    }
    Some(if parts.is_empty() { ROOT.into() } else { parts.join("/") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_cd_moves_and_anything_else_is_for_the_shell() {
        for (command, folder, expected) in [
            ("cd docs", ".", Some("docs")),
            ("cd ./docs/", ".", Some("docs")),
            ("cd ..", "docs/old", Some("docs")),
            ("cd ../new", "docs/old", Some("docs/new")),
            ("cd ..", "docs", Some(".")),
            ("cd", "docs", Some(".")),
            ("cd ~", "docs", Some(".")),
            ("cd 'my docs'", ".", Some("my docs")),
            ("cd ..", ".", Some("..")),
            ("cd /etc", ".", Some("/etc")),
            ("cd docs && ls", ".", None),
            ("cd $HOME", ".", None),
            ("cd \"$HOME\"", ".", None),
            ("cdrecord", ".", None),
            ("cd docs\nls", ".", None),
        ] {
            assert_eq!(after_cd(command, folder).as_deref(), expected, "{command}");
        }
    }
}
