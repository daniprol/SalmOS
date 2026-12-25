//! What a confined command can read outside of the workspace. All else in the person's home, such as
//! `~/.ssh`, their documents and SalmOS's own data, is missing here and so out of reach.

use std::env;
use std::path::{Path, PathBuf};

/// Programs, their libraries and the settings of the system.
const SYSTEM: [&str; 15] = [
    "/usr",
    "/bin",
    "/sbin",
    "/lib",
    "/lib32",
    "/lib64",
    "/opt",
    "/etc",
    "/proc",
    "/sys",
    "/dev/random",
    "/dev/urandom",
    "/nix",
    "/run/current-system",
    "/home/linuxbrew",
];
/// Everything that comes from these is nothing, and what goes in is lost.
pub const DEVICES: [&str; 3] = ["/dev/null", "/dev/zero", "/dev/full"];
/// Languages and their tools that people install in their home. None of these folders has keys. In
/// `~/.cargo`, for example, the file next to `bin` has some.
const TOOLS: [&str; 9] = [
    ".cargo/bin",
    ".rustup",
    ".nvm",
    ".volta",
    ".bun/bin",
    ".pyenv",
    ".local/bin",
    ".local/lib",
    ".local/share/uv",
];
/// Packages that were downloaded before. A command with the network gets its own instead, because it
/// could not add anything to these.
const PACKAGES: [&str; 4] = [".cargo/registry", ".cargo/git", "go/pkg/mod", ".m2/repository"];

/// The places of the system that this computer has.
pub fn system() -> Vec<PathBuf> {
    let mut places: Vec<PathBuf> = SYSTEM.into_iter().map(PathBuf::from).collect();
    // Often a link into /run, and without it there are no names in the network.
    places.extend(Path::new("/etc/resolv.conf").canonicalize());
    places
}

/// The folders in the person's home that a command can read, relative to it.
pub fn in_home(network: bool) -> impl Iterator<Item = &'static str> {
    TOOLS.into_iter().chain(PACKAGES.into_iter().filter(move |_| !network))
}

/// The folders with the person's own programs. One that has the whole home in it is left out.
pub fn programs(home: &Path) -> Vec<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_default();
    let folders = env::split_paths(&path).filter_map(|folder| folder.canonicalize().ok());
    let home = home.canonicalize().unwrap_or_else(|_| home.into());
    folders.filter(|folder| !home.starts_with(folder)).collect()
}
