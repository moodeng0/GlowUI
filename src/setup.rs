//! Puts GlowUI on this PC, and takes it off again. The installer and the app are the same file:
//! a downloaded copy shows the installer, and the installed copy runs the app.

use crate::{
    extras::cursors,
    folders::permission,
    settings::{Settings, set_starts_with_windows},
    system::{self, Folder, Value},
    taskbar::helper,
};
use std::{
    fs, io,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    thread::sleep,
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ACCESS_DENIED},
        System::{Com::*, Threading::*},
        UI::Shell::{IShellLinkW, ShellLink},
    },
    core::*,
};

/// Windows starts GlowUI with this word when you click Uninstall.
pub const REMOVE: &str = "--uninstall";

// ---- Signals between copies of GlowUI ----

/// Test copies have names of their own, so they never disturb the real one.
const fn signal(name: PCWSTR, for_tests: PCWSTR) -> PCWSTR {
    if cfg!(feature = "film") { for_tests } else { name }
}

/// The app exits when it hears this.
pub const CLOSE_SIGNAL: PCWSTR = signal(w!("GlowUI.Close"), w!("GlowUITest.Close"));
/// The app shows its window.
pub const OPEN_SIGNAL: PCWSTR = signal(w!("GlowUI.Open"), w!("GlowUITest.Open"));
/// Setup shows its window.
pub const SETUP_SIGNAL: PCWSTR = signal(w!("GlowUI.Setup"), w!("GlowUITest.Setup"));

/// Windows shows everything listed here under Settings > Apps.
fn apps_list() -> String {
    format!(r"{}\Uninstall\GlowUI", system::WINDOWS)
}

/// Windows runs everything listed here once, the next time you sign in.
fn next_sign_in() -> String {
    format!(r"{}\RunOnce", system::WINDOWS)
}
const HIDDEN: u32 = 0x08000000;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Your own user folder, so GlowUI doesn't need administrator permission.
fn folder() -> PathBuf {
    system::folder(Folder::Local).join("Programs").join("GlowUI")
}

fn app() -> PathBuf {
    folder().join("GlowUI.exe")
}

fn shortcut_in(place: Folder) -> PathBuf {
    system::folder(place).join("GlowUI.lnk")
}

fn this_file() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}

/// True for a finished copy that isn't the installed one, such as a download.
/// While you're building GlowUI, cargo has a file of its own next to it, and then it just runs as the app.
pub fn is_setup_copy() -> bool {
    let this = this_file();
    // The same file can be written in more than one way, so let Windows look it up.
    let is_installed = matches!((this.canonicalize(), app().canonicalize()), (Ok(this), Ok(app)) if this == app);
    !is_installed && !this.with_file_name(".cargo-lock").exists()
}

pub fn size() -> u64 {
    this_file().metadata().map_or(0, |m| m.len())
}

pub fn is_installed() -> bool {
    app().exists()
}

pub fn installed_version() -> Option<String> {
    match system::read(&apps_list(), "DisplayVersion") {
        Some(Value::Text(version)) => Some(version),
        _ => None,
    }
}

pub fn has_desktop_shortcut() -> bool {
    shortcut_in(Folder::Desktop).exists()
}

fn explain(problem: io::Error) -> String {
    format!("That didn't work: {problem}")
}

// ---- Installing ----

/// Stops with a few words about what's wrong if it can't.
pub fn install(starts_with_windows: bool, on_desktop: bool) -> std::result::Result<(), String> {
    close_running_copy()?;
    copy_app().map_err(explain)?;
    unsafe { _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    make_shortcut(&shortcut_in(Folder::StartMenu)).map_err(|e| explain(e.into()))?;
    if on_desktop {
        make_shortcut(&shortcut_in(Folder::Desktop)).map_err(|e| explain(e.into()))?;
    } else {
        let _ = fs::remove_file(shortcut_in(Folder::Desktop));
    }
    set_starts_with_windows(starts_with_windows, &app());
    add_to_apps_list();
    system::remove(&next_sign_in(), "GlowUI"); // it was removed before, and is wanted again
    Ok(())
}

fn copy_app() -> io::Result<()> {
    fs::create_dir_all(folder())?;
    // Copy to a spare name first, so stopping halfway never leaves a broken app behind.
    let spare = app().with_extension("exe.new");
    // Reading and writing it ourselves leaves out the "this came from the internet" mark.
    let done = fs::read(this_file()).and_then(|bytes| fs::write(&spare, bytes)).and_then(|_| {
        // The old file stays locked for a moment after the app closes.
        retry(|| fs::rename(&spare, app()))
    });
    if done.is_err() {
        let _ = fs::remove_file(&spare);
    }
    done
}

fn retry(mut action: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    for _ in 0..20 {
        if action().is_ok() {
            return Ok(());
        }
        sleep(Duration::from_millis(250));
    }
    action()
}

fn make_shortcut(path: &Path) -> Result<()> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(app().as_os_str()))?;
        link.SetWorkingDirectory(&HSTRING::from(folder().as_os_str()))?;
        link.SetDescription(w!("Change how Windows looks"))?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(path.as_os_str()), true)
    }
}

fn add_to_apps_list() {
    let text = |words: String| Value::Text(words);
    let app = app();
    for (name, value) in [
        ("DisplayName", text("GlowUI".into())),
        ("DisplayVersion", text(VERSION.into())),
        ("DisplayIcon", text(app.display().to_string())),
        ("Publisher", text("Glowware".into())),
        ("InstallLocation", text(folder().display().to_string())),
        ("UninstallString", text(format!("\"{}\" {REMOVE}", app.display()))),
        ("EstimatedSize", Value::Number((size() / 1024) as u32)), // in KB
        ("NoModify", Value::Number(1)),
        ("NoRepair", Value::Number(1)),
    ] {
        system::write(&apps_list(), name, value);
    }
}

/// Opens the installed app the way clicking its shortcut would, even if setup is running as administrator.
pub fn open_app() {
    let _ = Command::new("explorer.exe").raw_arg(format!("\"{}\"", app().display())).spawn();
}

// ---- Removing ----

/// Returns false if you didn't let it take out the part for Task Manager.
pub fn remove(also_settings: bool) -> std::result::Result<bool, String> {
    close_running_copy()?;
    set_starts_with_windows(false, &app());
    let _ = fs::remove_file(shortcut_in(Folder::StartMenu));
    let _ = fs::remove_file(shortcut_in(Folder::Desktop));
    // Cursors stay when GlowUI closes, but not when it's gone.
    if let Some(before) = Settings::load().cursors_before {
        cursors::restore(&before);
        let mut settings = Settings::load();
        settings.cursors_before = None;
        settings.cursors.set = Default::default();
        settings.save();
    }
    if also_settings {
        Settings::delete_all();
    }
    // This one sits in a folder that only an administrator can change.
    let left_some = permission::is_given() && permission::take_back().is_err();
    // Windows Explorer keeps the helper open until it closes, so what can't be deleted now goes at the next sign-in.
    let helper = helper::folder();
    if helper.exists() && fs::remove_dir_all(&helper).is_err() {
        system::write(&next_sign_in(), "GlowUI", Value::Text(format!("cmd.exe /d /c rmdir /s /q \"{}\"", helper.display())));
    }
    system::remove_all(&apps_list());
    Ok(!left_some)
}

/// A program can't delete itself while it's running, so this leaves a small hidden command behind that
/// keeps trying for about 20 seconds. Call it right before closing.
pub fn delete_app_after_closing() {
    let (app, folder) = (app(), folder());
    let (app, folder) = (app.display(), folder.display());
    let command = format!("for /l %i in (1,1,20) do (del /f /q \"{app}\" & if exist \"{app}\" (ping -n 2 127.0.0.1 >nul) else (rmdir \"{folder}\" & exit))");
    let _ = Command::new("cmd.exe").raw_arg(format!("/d /c \"{command}\"")).creation_flags(HIDDEN).current_dir(std::env::temp_dir()).spawn();
}

// ---- Closing the copy that's running now ----

/// True if a copy is listening for it, or nothing if we're not allowed to know.
fn has(signal: PCWSTR, sends: bool) -> Option<bool> {
    unsafe {
        match OpenEventW(EVENT_MODIFY_STATE, false, signal) {
            Ok(event) => {
                if sends {
                    let _ = SetEvent(event);
                }
                let _ = CloseHandle(event);
                Some(true)
            }
            Err(problem) if problem.code() == ERROR_ACCESS_DENIED.to_hresult() => None, // it was started as administrator
            Err(_) => Some(false),
        }
    }
}

const GLOWBAR: PCWSTR = signal(w!("Glowbar.Close"), w!("GlowbarTest.Close"));

pub fn is_glowbar_open() -> bool {
    has(GLOWBAR, false) == Some(true)
}

/// Asks Glowbar to exit, and waits until it has put the taskbar back. True if it was open.
pub fn close_glowbar() -> bool {
    if has(GLOWBAR, true) != Some(true) {
        return false;
    }
    for _ in 0..40 {
        sleep(Duration::from_millis(150));
        if !is_glowbar_open() {
            break;
        }
    }
    true
}

fn close_running_copy() -> std::result::Result<(), String> {
    if has(CLOSE_SIGNAL, true).is_some() {
        for _ in 0..50 {
            if has(OPEN_SIGNAL, false) == Some(false) {
                return Ok(());
            }
            sleep(Duration::from_millis(200));
        }
    }
    Err("GlowUI is still open. Right-click its icon near the clock, click Exit, then try again.".into())
}
