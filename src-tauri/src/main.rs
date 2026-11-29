#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[cfg(windows)]
mod assets;
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod update;
#[cfg(windows)]
fn main() {
    desktop::run()
}
#[cfg(not(windows))]
fn main() {
    eprintln!("The desktop shell targets Windows 10/11.")
}
