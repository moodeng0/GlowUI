//! Windows runs Task Manager as administrator, and other programs can't reach into those. So GlowUI has to ask you for
//! permission, once.
//!
//! What you say yes to is a copy of GlowUI and its helper in Program Files, and a task that starts that copy. GlowUI
//! starts the task when you open Task Manager. The copy lets the helper into Task Manager and closes again, so nothing
//! runs as administrator the rest of the time.
//!
//! Everything that runs as administrator here only uses files from Program Files. A normal program can't change those,
//! so nobody can use this to get in.

use super::task_manager::find_window;
use crate::{
    system,
    taskbar::{helper::{self, Line}, notes::{TASKS_VERSION, TaskNotes}, styler::process_of},
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::*,
        Security::{Authorization::ConvertSidToStringSidW, *},
        Storage::FileSystem::{MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW},
        System::{Com::*, TaskScheduler::*, Threading::*, Variant::VARIANT, WindowsProgramming::GetUserNameW},
        UI::{Shell::*, WindowsAndMessaging::{GetForegroundWindow, SW_HIDE}},
    },
    core::*,
};

/// GlowUI starts itself with one of these words.
const ALLOW: &str = "--allow-task-manager";
const REACH: &str = "--reach-task-manager";
const FORGET: &str = "--forget-task-manager";

/// Does what one of the words says. Returns true if that was one of ours, and how it went.
pub fn answer(words: &[String]) -> Option<bool> {
    let work = match words.first()?.as_str() {
        ALLOW => allow,
        REACH => reach,
        FORGET => forget,
        _ => return None,
    };
    unsafe { _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    Some(work().is_ok())
}

// ---- Asking, as a normal program ----

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Problem {
    /// You said no
    Declined,
    Failed,
}

/// False if GlowUI can already do what Task Manager can: without administrators, or when it's running as one itself.
pub fn is_needed() -> bool {
    #[cfg(feature = "film")]
    if let Ok(answer) = std::env::var("GLOWUI_NEEDS_PERMISSION") {
        return answer == "1";
    }
    let mut kind = TOKEN_ELEVATION_TYPE::default();
    let known = with_token(|token| unsafe {
        let mut size = 0;
        GetTokenInformation(token, TokenElevationType, Some(&mut kind as *mut _ as _), size_of_val(&kind) as u32, &mut size)
    });
    known.is_ok() && kind == TokenElevationTypeLimited
}

/// True if you said yes before.
pub fn is_given() -> bool {
    app().is_file() && helper_file(&app()).is_file() && tasks().and_then(|all| unsafe { all.GetTask(&task_name()?) }).is_ok()
}

/// Shows the window where Windows asks for permission, and waits until it's done.
pub fn ask() -> std::result::Result<(), Problem> {
    start_as_administrator(ALLOW)
}

/// Takes the permission back. Windows has to ask for that too.
pub fn take_back() -> std::result::Result<(), Problem> {
    start_as_administrator(FORGET)
}

fn start_as_administrator(word: &str) -> std::result::Result<(), Problem> {
    let this = std::env::current_exe().map_err(|_| Problem::Failed)?;
    let (this, word) = (HSTRING::from(this.as_os_str()), HSTRING::from(word));
    let mut start = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        hwnd: my_front_window(),
        lpVerb: if cfg!(feature = "film") { w!("open") } else { w!("runas") },
        lpFile: PCWSTR(this.as_ptr()),
        lpParameters: PCWSTR(word.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    const MOST: u32 = 60_000;
    unsafe {
        ShellExecuteExW(&mut start).map_err(|e| if e.code() == ERROR_CANCELLED.to_hresult() { Problem::Declined } else { Problem::Failed })?;
        let mut result = 1;
        WaitForSingleObject(start.hProcess, MOST);
        let _ = GetExitCodeProcess(start.hProcess, &mut result);
        let _ = CloseHandle(start.hProcess);
        if result == 0 { Ok(()) } else { Err(Problem::Failed) }
    }
}

/// You just clicked something in it, so that's where Windows should ask.
fn my_front_window() -> HWND {
    let front = unsafe { GetForegroundWindow() };
    if process_of(front.0 as isize) == std::process::id() { front } else { HWND::default() }
}

/// Starts the copy that may reach Task Manager. It takes a moment to get there.
pub fn use_it() -> Result<()> {
    unsafe { tasks()?.GetTask(&task_name()?)?.Run(&VARIANT::default()).map(|_| ()) }
}

// ---- Where everything is ----

/// Tests may not touch the real one, and can't be administrator.
const TASK: &str = if cfg!(feature = "film") { "GlowUI test" } else { "GlowUI Task Manager" };
const RUNS_AS: &str = if cfg!(feature = "film") { "LeastPrivilege" } else { "HighestAvailable" };

fn folder() -> PathBuf {
    system::folder(system::Folder::ProgramFiles).join("GlowUI")
}

/// The copy that runs as administrator. It only changes when the notes for Task Manager do, so most updates of GlowUI
/// leave it alone.
fn app() -> PathBuf {
    folder().join(format!("Task Manager {TASKS_VERSION}")).join("GlowUI.exe")
}

fn helper_file(app: &Path) -> PathBuf {
    app.with_file_name("helper.dll")
}

/// Everyone who uses this PC has a task of their own.
fn task_name() -> Result<BSTR> {
    let (mut name, mut length) = ([0u16; 257], 257);
    unsafe { GetUserNameW(Some(PWSTR(name.as_mut_ptr())), &mut length)? };
    Ok(BSTR::from(format!("{TASK} ({})", String::from_utf16_lossy(&name[..length as usize - 1]))))
}

fn tasks() -> Result<ITaskFolder> {
    unsafe {
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let here = VARIANT::default();
        service.Connect(&here, &here, &here, &here)?;
        service.GetFolder(&BSTR::from("\\"))
    }
}

fn with_token<T>(look: impl FnOnce(HANDLE) -> Result<T>) -> Result<T> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let result = look(token);
        let _ = CloseHandle(token);
        result
    }
}

/// How Windows writes down who you are, such as S-1-5-21-…
fn who() -> Result<String> {
    with_token(|token| unsafe {
        let mut room = [0u64; 32];
        let mut size = 0;
        GetTokenInformation(token, TokenUser, Some(room.as_mut_ptr() as _), size_of_val(&room) as u32, &mut size)?;
        let mut text = PWSTR::null();
        ConvertSidToStringSidW((*(room.as_ptr() as *const TOKEN_USER)).User.Sid, &mut text)?;
        let who = text.to_string();
        LocalFree(Some(HLOCAL(text.0 as _)));
        Ok(who?)
    })
}

// ---- As administrator ----

/// You said yes: puts the copy and its task in place.
fn allow() -> Result<()> {
    let app = app();
    let home = app.parent().unwrap_or(&app);
    fs::create_dir_all(home)?;
    put(&app, &fs::read(std::env::current_exe()?)?)?;
    put(&helper_file(&app), helper::HELPER)?;

    let who = who()?;
    // Administrators can change the task. You can look at it and start it, and nobody else can do anything.
    let rules = format!("O:BAD:P(A;;FA;;;BA)(A;;FA;;;SY)(A;;GRGX;;;{who})");
    unsafe {
        let none = VARIANT::default();
        let rules = if cfg!(feature = "film") { none.clone() } else { VARIANT::from(BSTR::from(rules)) };
        tasks()?.RegisterTask(&task_name()?, &BSTR::from(describe(&app, &who)), TASK_CREATE_OR_UPDATE.0, &none, &none, TASK_LOGON_INTERACTIVE_TOKEN, &rules)?;
    }
    // What an older version left
    for old in fs::read_dir(folder())?.flatten().map(|entry| entry.path()).filter(|path| path != home) {
        delete(&old);
    }
    Ok(())
}

/// It has no times to start at, so it only ever runs when GlowUI asks for it.
fn describe(app: &Path, who: &str) -> String {
    let app = app.display().to_string().replace('&', "&amp;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Author>Glowware</Author>
    <Description>Lets GlowUI change how Task Manager looks. It only runs for a moment, when you open Task Manager. You can take this permission back in GlowUI, on the page called Settings.</Description>
  </RegistrationInfo>
  <Principals>
    <Principal id="Author">
      <UserId>{who}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>{RUNS_AS}</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <ExecutionTimeLimit>PT1M</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>"{app}"</Command>
      <Arguments>{REACH}</Arguments>
    </Exec>
  </Actions>
</Task>"#
    )
}

/// Task Manager may have the old file open. Then that one can't be changed, but it can get another name.
fn put(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if fs::read(path).is_ok_and(|old| old == bytes) {
        return Ok(());
    }
    if fs::write(path, bytes).is_ok() {
        return Ok(());
    }
    let aside = path.with_extension(format!("{}.old", std::process::id()));
    fs::rename(path, &aside)?;
    delete(&aside);
    fs::write(path, bytes)
}

/// What's still open goes when Windows starts again.
fn delete(path: &Path) {
    let is_folder = path.is_dir();
    for inside in fs::read_dir(path).into_iter().flatten().flatten() {
        delete(&inside.path());
    }
    let done = if is_folder { fs::remove_dir(path) } else { fs::remove_file(path) };
    if done.is_err() {
        unsafe { _ = MoveFileExW(&HSTRING::from(path.as_os_str()), PCWSTR::null(), MOVEFILE_DELAY_UNTIL_REBOOT) };
    }
}

/// Lets the helper into Task Manager. This is the only thing the task does.
fn reach() -> Result<()> {
    let nothing = || Error::from(E_FAIL);
    let window = find_window().ok_or_else(nothing)?;
    let process = process_of(window.0 as isize);
    // Everyone can give a window that name, so look who made it.
    if !system::program_path(process).is_some_and(|path| path.eq_ignore_ascii_case(&real_path())) {
        return Err(nothing());
    }
    // GlowUI makes the notes before it starts the task. If they're not there, someone else did.
    let line = Line::<TaskNotes>::find(process)?;
    if line.start_with(window, &helper_file(&std::env::current_exe()?)) { Ok(()) } else { Err(nothing()) }
}

fn real_path() -> String {
    system::folder(system::Folder::System).join("Taskmgr.exe").display().to_string()
}

fn forget() -> Result<()> {
    unsafe {
        let all = tasks()?;
        let mine = task_name()?;
        if all.GetTask(&mine).is_ok() {
            all.DeleteTask(&mine, 0)?;
        }
        // Someone else on this PC may still use the files.
        let left = all.GetTasks(TASK_ENUM_HIDDEN.0)?;
        for i in 1..=left.Count()? {
            if String::from_utf16_lossy(&left.get_Item(&VARIANT::from(i))?.Name()?).starts_with(TASK) {
                return Ok(());
            }
        }
    }
    delete(&folder());
    Ok(())
}
