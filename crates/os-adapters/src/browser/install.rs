//! How to get a Chromium on a computer that has none.
//!
//! The program comes from the system or from Google, so that it is kept up to date like everything
//! else on the computer. SalmOS only writes the command into the terminal. The person starts it.

#[cfg(unix)]
use std::fs;

/// The command for this computer, or an empty text when nobody knows it.
pub fn command() -> String {
    #[cfg(windows)]
    return "winget install Google.Chrome".into();
    #[cfg(unix)]
    if cfg!(target_os = "macos") {
        "brew install --cask google-chrome".into()
    } else {
        let about = fs::read_to_string("/etc/os-release").unwrap_or_default();
        for_linux(&about, std::env::consts::ARCH).into()
    }
}

const APT: &str = "sudo apt install chromium";
const SNAP: &str = "sudo snap install chromium";
/// Ubuntu has Chromium only as a snap. This one starts faster, and works in the same way everywhere.
const DEB: &str = "d=$(mktemp -d) && wget -O $d/chrome.deb \
    https://dl.google.com/linux/direct/google-chrome-stable_current_amd64.deb && \
    sudo apt install $d/chrome.deb";
const RPM: &str =
    "sudo dnf install https://dl.google.com/linux/direct/google-chrome-stable_current_x86_64.rpm";

/// `about` is the text of `/etc/os-release`.
#[cfg_attr(windows, allow(dead_code))]
fn for_linux(about: &str, processor: &str) -> &'static str {
    let value = |name: &str| {
        let line = about.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix('='));
        line.unwrap_or_default().trim_matches('"')
    };
    let is_usual = processor == "x86_64";
    // The system itself, and then those that it is made from.
    for system in [value("ID")].into_iter().chain(value("ID_LIKE").split(' ')) {
        return match system {
            "ubuntu" if is_usual => DEB,
            "ubuntu" => SNAP,
            "debian" | "linuxmint" | "raspbian" => APT,
            "fedora" if value("ID") == "fedora" => "sudo dnf install chromium",
            "fedora" | "rhel" if is_usual => RPM,
            "arch" => "sudo pacman -S chromium",
            "suse" | "opensuse" => "sudo zypper install chromium",
            "alpine" => "doas apk add chromium",
            _ => continue,
        };
    }
    ""
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_system_has_its_own_command() {
        for (about, processor, expected) in [
            ("NAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\n", "x86_64", DEB),
            ("ID=ubuntu\nID_LIKE=debian", "aarch64", SNAP),
            ("ID=pop\nID_LIKE=\"ubuntu debian\"", "x86_64", DEB),
            ("ID=linuxmint\nID_LIKE=\"ubuntu debian\"", "x86_64", APT),
            ("ID=debian", "aarch64", APT),
            ("ID=fedora", "aarch64", "sudo dnf install chromium"),
            ("ID=\"rocky\"\nID_LIKE=\"rhel centos fedora\"", "x86_64", RPM),
            ("ID=manjaro\nID_LIKE=arch", "x86_64", "sudo pacman -S chromium"),
            (
                "ID=\"opensuse-leap\"\nID_LIKE=\"suse opensuse\"",
                "x86_64",
                "sudo zypper install chromium",
            ),
            ("ID=nixos", "x86_64", ""),
            ("", "x86_64", ""),
        ] {
            assert_eq!(for_linux(about, processor), expected, "{about}");
        }
    }
}
