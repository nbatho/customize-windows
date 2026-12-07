#![cfg_attr(
    all(windows, target_arch = "x86_64", not(test)),
    windows_subsystem = "windows"
)]

#[cfg(all(windows, target_arch = "x86_64"))]
mod windows;

#[cfg(all(windows, target_arch = "x86_64"))]
fn main() -> std::process::ExitCode {
    let desktop = std::env::args_os().nth(1).is_none();
    match windows::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            if desktop {
                windows::show_startup_error(&error);
            } else {
                eprintln!("{error}");
            }
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
fn main() {
    eprintln!("This prototype requires Windows 11 x64.");
    std::process::exit(1);
}
