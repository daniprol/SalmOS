//! Where SalmOS keeps its files, when no flag says something else.
//!
//! An installed program has the folder `apps` next to it, and works from any place. Its files are in
//! the home of the person, outside of the folder of the program, so an update or a removal of SalmOS
//! doesn't touch them. Every other program, such as one from `cargo run`, uses the folder that it is
//! started in, so that a developer's desktop stays apart from the installed one.

use std::env;
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
pub struct Folders {
    /// The Lua apps that came with an installed program.
    pub bundled_apps: Option<PathBuf>,
    pub workspace: PathBuf,
    pub data: PathBuf,
    pub apps: PathBuf,
    pub drawer: PathBuf,
    pub builds: PathBuf,
    pub skills: PathBuf,
    pub themes: PathBuf,
}

impl Folders {
    /// The folders of the program that is running.
    pub fn new() -> Self {
        // A link such as ~/.local/bin/salmos is not where the program is.
        let program = env::current_exe().and_then(|path| path.canonicalize()).ok();
        let bundled_apps =
            program.and_then(|it| Some(it.parent()?.join("apps"))).filter(|apps| apps.is_dir());
        let home = env::home_dir().filter(|home| home.is_absolute());
        match (bundled_apps, home) {
            (Some(apps), Some(home)) => Folders::installed(apps, &home, data_home(&home)),
            _ => Folders::in_this_folder(),
        }
    }

    fn installed(bundled_apps: PathBuf, home: &Path, data_home: PathBuf) -> Self {
        let own = data_home.join(if cfg!(windows) { "SalmOS" } else { "salmos" });
        Folders {
            bundled_apps: Some(bundled_apps),
            workspace: home.join("SalmOS"),
            data: own.join("salmos.db"),
            apps: own.join("apps"),
            drawer: own.join("drawer"),
            builds: own.join("builds"),
            skills: own.join("skills"),
            themes: own.join("themes"),
        }
    }

    fn in_this_folder() -> Self {
        Folders {
            bundled_apps: None,
            workspace: "./workspace".into(),
            data: "./.salmos/salmos.db".into(),
            apps: "./apps".into(),
            drawer: "./.salmos/apps".into(),
            builds: "./.salmos/builds".into(),
            skills: "./.salmos/skills".into(),
            themes: "./themes".into(),
        }
    }
}

/// Where programs keep the data of this person. The installers know these places too.
fn data_home(home: &Path) -> PathBuf {
    let (name, usual) = if cfg!(windows) {
        ("LOCALAPPDATA", "AppData/Local")
    } else {
        ("XDG_DATA_HOME", ".local/share")
    };
    let chosen = env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
    chosen.unwrap_or_else(|| home.join(usual))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_from_the_repository_stays_in_its_folder() {
        assert_eq!(Folders::new(), Folders::in_this_folder());
    }

    #[test]
    fn no_file_of_an_installed_program_is_in_the_workspace() {
        let home = Path::new("/home/ana");
        let folders = Folders::installed("/opt/salmos/apps".into(), home, data_home(home));
        assert_eq!(folders.workspace, home.join("SalmOS"));
        let Folders { data, apps, drawer, builds, skills, themes, .. } = &folders;
        for path in [data, apps, drawer, builds, skills, themes] {
            assert!(!path.starts_with(&folders.workspace), "{path:?}");
        }
    }
}
