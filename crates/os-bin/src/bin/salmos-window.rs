//! Opens SalmOS from the Start menu of Windows. There a program is either for the terminal or for the
//! screen, and `salmos` is for the terminal, so it would come with an empty black window. This one starts
//! it without that, and shows the reason when it can't start. Other systems don't need it.

#![windows_subsystem = "windows"]

#[cfg(windows)]
fn main() -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const SHOW: &str = "Add-Type -AssemblyName PresentationFramework; \
                        [Windows.MessageBox]::Show($env:SALMOS_PROBLEM, 'SalmOS')";

    let program = std::env::current_exe()?.with_file_name("salmos.exe");
    let ended = Command::new(program)
        .args(std::env::args_os().skip(1))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    if !ended.status.success() {
        let problem = String::from_utf8_lossy(&ended.stderr);
        Command::new("powershell")
            .args(["-NoProfile", "-Command", SHOW])
            .env("SALMOS_PROBLEM", problem.trim())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("this is only for Windows. Start `salmos`");
}
