#![windows_subsystem = "windows"]

mod app;
mod extras;
#[cfg(feature = "film")]
mod film;
mod folders;
mod settings;
mod setup;
mod system;
mod taskbar;
mod tray;
mod ui;
mod updates;
mod views;

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(feature = "film")]
    if words.first().is_some_and(|word| word == "--film") {
        return film::run(&words[1..]);
    }
    if let Some(worked) = folders::permission::answer(&words) {
        std::process::exit(!worked as i32);
    }
    app::run(&words);
}
