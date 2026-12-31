//! Commands for the tests, in the language of the shell of this system.

use std::io::Read;
use std::path::Path;

pub fn by_system<'a>(sh: &'a str, power_shell: &'a str) -> &'a str {
    if cfg!(windows) { power_shell } else { sh }
}

/// A command that writes exactly this text into a file. The text has no quotes.
pub fn writes(text: &str, path: &str) -> String {
    if cfg!(windows) {
        format!("[IO.File]::WriteAllText(\"$pwd/{path}\", \"{}\")", text.replace('\n', "`n"))
    } else {
        format!("printf '{}' > {path}", text.replace('\n', "\\n"))
    }
}

/// A program that starts another one, which says `ready` and then does nothing for a long time. The
/// two are connected with the test, which sees by that when they are gone.
pub struct Sleeper {
    pub command: String,
    #[cfg(unix)]
    pipe: std::path::PathBuf,
    #[cfg(windows)]
    listener: std::net::TcpListener,
}

#[cfg(unix)]
impl Sleeper {
    pub fn new(folder: &Path) -> Self {
        let command = "mkfifo pipe; (sleep 1000 > pipe) & echo ready; wait".into();
        Sleeper { command, pipe: folder.join("pipe") }
    }

    /// Call it when the program is ready. Reading what it returns ends with the program.
    pub fn connect(&self) -> impl Read {
        std::fs::File::open(&self.pipe).unwrap()
    }
}

#[cfg(windows)]
impl Sleeper {
    pub fn new(_folder: &Path) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let inner = format!("$c = New-Object Net.Sockets.TcpClient ''127.0.0.1'', {port}");
        let inner = format!("{inner}; echo ready; Start-Sleep 1000");
        Sleeper { command: format!("powershell -NoProfile -Command '{inner}'"), listener }
    }

    /// Waits for the program. Reading what it returns ends with the program.
    pub fn connect(&self) -> impl Read {
        self.listener.accept().unwrap().0
    }
}

/// The end of a command that waits until the test lets it go on.
pub struct Gate {
    pub command: String,
    #[cfg(windows)]
    listener: std::net::TcpListener,
}

#[cfg(unix)]
impl Gate {
    pub fn new() -> Self {
        Gate { command: "cat gate".into() }
    }

    /// Call it before the command runs in this folder.
    pub fn build(&self, folder: &Path) {
        let mut command = std::process::Command::new("mkfifo");
        assert!(command.arg(folder.join("gate")).status().unwrap().success());
    }

    /// Waits until the command is there. It goes on when what this returns is dropped.
    pub fn meet(&self, folder: &Path) -> std::fs::File {
        std::fs::File::options().write(true).open(folder.join("gate")).unwrap()
    }
}

#[cfg(windows)]
impl Gate {
    pub fn new() -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let connect = format!("$c = New-Object Net.Sockets.TcpClient '127.0.0.1', {port}");
        Gate { command: format!("{connect}; $null = $c.GetStream().ReadByte()"), listener }
    }

    pub fn build(&self, _folder: &Path) {}

    /// Waits until the command is there. It goes on when what this returns is dropped.
    pub fn meet(&self, _folder: &Path) -> std::net::TcpStream {
        self.listener.accept().unwrap().0
    }
}

/// Waits until nobody is at the other end. Windows calls that an error.
pub fn wait_for_the_end(mut connection: impl Read) {
    let _ = connection.read_to_end(&mut Vec::new());
}

/// A folder that nobody can read, until this is gone.
#[cfg(unix)]
pub struct Closed(std::path::PathBuf);

#[cfg(unix)]
impl Closed {
    /// `None` for root, who can read everything.
    pub fn new(folder: &Path) -> Option<Self> {
        let closed = Closed(folder.into());
        closed.set(0);
        if std::fs::read_dir(folder).is_ok() {
            eprintln!("SKIPPED: root can read every folder");
            return None;
        }
        Some(closed)
    }

    fn set(&self, mode: u32) {
        let permissions = std::os::unix::fs::PermissionsExt::from_mode(mode);
        std::fs::set_permissions(&self.0, permissions).unwrap();
    }
}

#[cfg(unix)]
impl Drop for Closed {
    fn drop(&mut self) {
        self.set(0o755);
    }
}
