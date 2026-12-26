//! The program in the web page. The browser calls it for every frame.

use std::process::ExitCode;

#[cfg(target_os = "emscripten")]
fn main() -> ExitCode {
    let mut page = match os_web::page::Page::open(std::path::Path::new("/page")) {
        Ok(page) => page,
        Err(error) => {
            eprintln!("SalmOS can't start: {error}");
            return ExitCode::FAILURE;
        }
    };
    let turn = move || {
        if let Err(error) = page.turn() {
            eprintln!("SalmOS: {error}");
        }
    };
    emscripten_functions::emscripten::set_main_loop(turn, 0, false);
    ExitCode::SUCCESS
}

#[cfg(not(target_os = "emscripten"))]
fn main() -> ExitCode {
    eprintln!("This program only runs in a web page. Build it with crates/os-web/build.sh");
    ExitCode::FAILURE
}
