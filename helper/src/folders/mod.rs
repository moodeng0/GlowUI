//! What GlowUI does with the windows of File Explorer: glass, folder sizes and smooth scrolling.
//! It has nothing to do with the taskbar, so the two never wait for each other.

mod dark;
mod glass;
mod imports;
mod paint;
mod scroll;
mod sizes;
mod tasks;
mod top;

use crate::{
    listen::{self, FOREVER, Line},
    log,
    notes::{self, FolderLook, FolderNotes, TaskLook, TaskNotes, extra},
    safely,
    windows::*,
};
use std::{
    sync::{
        LazyLock, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicI32, AtomicPtr, Ordering::{Relaxed, SeqCst}},
    },
    thread,
    time::Duration,
};
use windows_core::*;

static STARTED: AtomicBool = AtomicBool::new(false);
/// The same code can run in Task Manager, which is made a lot like a folder window.
static IS_TASK_MANAGER: LazyLock<bool> = LazyLock::new(|| crate::search::program() == "taskmgr.exe");
/// Wakes up the thread that listens to GlowUI
static ASKED: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(core::ptr::null_mut());
/// How everything should look right now
static LOOK: Mutex<FolderLook> = Mutex::new(FolderLook { glass: 0, color: 0, windows: 0, extras: 0, scroll_reach: 100, scroll_time: 0 });

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn look() -> FolderLook {
    *lock(&LOOK)
}

/// This runs inside a call from Windows, so it only gets things going.
pub fn start() {
    if !STARTED.swap(true, SeqCst) {
        stay();
        thread::spawn(|| safely("folders stopped", listen));
    }
}

pub use top::connected;

/// The module this code is in.
pub fn me() -> HMODULE {
    const BY_ADDRESS: u32 = 4;
    const UNCHANGED: u32 = 2;
    let mut module = core::ptr::null_mut();
    unsafe { _ = GetModuleHandleExW(BY_ADDRESS | UNCHANGED, PCWSTR(start as *const u16), &mut module) };
    module
}

/// Windows would take the helper out again as soon as GlowUI lets go. Parts of Explorer point to it, so it has to stay.
fn stay() {
    const BY_ADDRESS: u32 = 4;
    const FOR_GOOD: u32 = 1;
    let mut module = core::ptr::null_mut();
    unsafe { _ = GetModuleHandleExW(BY_ADDRESS | FOR_GOOD, PCWSTR(start as *const u16), &mut module) };
}

fn listen() -> Result<()> {
    if *IS_TASK_MANAGER {
        let Some(line) = listen::open::<TaskNotes>(notes::TASKS) else { return Ok(()) };
        // There's never a log here: this runs as administrator, and anyone can put something else in its place.
        log::KEEP.store(cfg!(feature = "dev"), Relaxed);
        let notes = line.notes;
        notes.version.store(notes::TASKS_VERSION, SeqCst);
        return work(&line, [&notes.asked, &notes.answered, &notes.found], || TaskLook::read(notes).for_folders(), || TaskLook::default().write(notes));
    }
    let Some(line) = listen::open::<FolderNotes>(notes::FOLDERS) else { return Ok(()) };
    let notes = line.notes;
    let read = || {
        log::KEEP.store(notes.keep_log.load(SeqCst) != 0, Relaxed);
        FolderLook::read(notes)
    };
    notes.version.store(notes::VERSION, SeqCst);
    work(&line, [&notes.asked, &notes.answered, &notes.found], read, || FolderLook::default().write(notes))
}

/// Does what GlowUI asks for, forever. `forget` clears the notes, for when GlowUI is gone.
fn work<T>(line: &Line<T>, [asked, answered, found]: [&AtomicI32; 3], read: impl Fn() -> FolderLook, forget: impl Fn()) -> Result<()> {
    let mut watch: HWINEVENTHOOK = core::ptr::null_mut();
    ASKED.store(line.asked, SeqCst);
    loop {
        let request = asked.load(SeqCst);
        let look = read();
        *lock(&LOOK) = look;
        log!("folders: {look:X?}");
        if look.is_normal() != watch.is_null() {
            // Only hear about new windows while there's something to do with them.
            watch = if look.is_normal() { stop_watching(watch) } else { start_watching() };
        }
        safely("folder sizes", || sizes::set(look.has(extra::FOLDER_SIZES)));
        scroll::set(look.has(extra::SMOOTH_SCROLLING));
        found.store(safely("folders", || Ok(glass::draw(look))).unwrap_or(0), SeqCst);
        answered.store(request, SeqCst);
        unsafe { _ = SetEvent(line.answered) };

        // Nothing is different, so there's nothing to undo when GlowUI closes.
        let waits = [line.asked, line.here];
        let count = if look.is_normal() { 1 } else { 2 };
        if unsafe { WaitForMultipleObjects(count, waits.as_ptr(), false.into(), FOREVER) } != 0 {
            unsafe { _ = ReleaseMutex(line.here) };
            log!("GlowUI has closed");
            forget();
        }
    }
}

/// Goes through all windows again, like when GlowUI asks for something.
fn look_again() {
    let asked = ASKED.load(SeqCst);
    if !asked.is_null() {
        unsafe { _ = SetEvent(asked) };
    }
}

// ---- New windows ----

const CREATED: u32 = 0x8000;
const DESTROYED: u32 = 0x8001;
const SHOWN: u32 = 0x8002;

fn start_watching() -> HWINEVENTHOOK {
    const IN_CONTEXT: u32 = 4;
    unsafe { SetWinEventHook(CREATED, SHOWN, me(), Some(window_changed), GetCurrentProcessId(), 0, IN_CONTEXT) }
}

fn stop_watching(watch: HWINEVENTHOOK) -> HWINEVENTHOOK {
    unsafe { _ = UnhookWinEvent(watch) };
    core::ptr::null_mut()
}

/// Windows calls this on the thread the window belongs to, right when it happens.
unsafe extern "system" fn window_changed(_: HWINEVENTHOOK, event: u32, window: HWND, object: i32, part: i32, _: u32, _: u32) {
    if object == 0 && part == 0 && !window.is_null() {
        safely("a new window", || {
            match event {
                CREATED | SHOWN => {
                    scroll::window_came(window);
                    glass::window_came(window, event == SHOWN);
                }
                DESTROYED => {
                    scroll::window_went(window);
                    glass::window_went(window);
                    dark::window_went(window);
                }
                _ => {}
            }
            Ok(())
        });
    }
}

// ---- Doing something on the thread of a window ----

/// Some things in a window may only be touched by the thread that made it. This waits until `work` is done there, and
/// returns false if the window was too busy.
pub fn on_thread_of(window: HWND, work: &mut dyn FnMut()) -> bool {
    const BEFORE_MESSAGES: i32 = 4;
    const SKIP_IF_STUCK: u32 = 2;
    const MOST: u32 = 3000;
    const TRIES: u32 = 5;
    let thread = thread_of(window);
    if thread == unsafe { GetCurrentThreadId() } {
        work();
        return true;
    }
    // Only sent while we wait here, so it's gone before the work is.
    let mut work: (bool, &mut dyn FnMut()) = (false, work);
    unsafe {
        let hook = SetWindowsHookExW(BEFORE_MESSAGES, Some(run_work), me() as _, thread);
        if hook.is_null() {
            return false;
        }
        for i in 0..TRIES {
            let mut answer = 0;
            SendMessageTimeoutW(window, work_message(), 0, &mut work as *mut _ as LPARAM, SKIP_IF_STUCK, MOST, &mut answer);
            if work.0 || !IsWindow(window).as_bool() {
                break;
            }
            log!("{} is busy, try {i}", class(window));
            thread::sleep(Duration::from_millis(100));
        }
        let _ = UnhookWindowsHookEx(hook);
    }
    work.0
}

fn work_message() -> u32 {
    static MESSAGE: LazyLock<u32> = LazyLock::new(|| unsafe { RegisterWindowMessageW(w!("GlowUI.Work")) });
    *MESSAGE
}

unsafe extern "system" fn run_work(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let sent = &*(l as *const CWPSTRUCT);
        if code == 0 && sent.message == work_message() && sent.lParam != 0 {
            let work = &mut *(sent.lParam as *mut (bool, &mut dyn FnMut()));
            safely("work", || {
                (work.1)();
                Ok(())
            });
            work.0 = true;
        }
        CallNextHookEx(core::ptr::null_mut(), code, w, l)
    }
}

// ---- Small shortcuts ----

pub fn class(window: HWND) -> String {
    let mut name = [0u16; 128];
    let length = unsafe { GetClassNameW(window, PWSTR(name.as_mut_ptr()), name.len() as i32) };
    String::from_utf16_lossy(&name[..length.max(0) as usize])
}

pub fn thread_of(window: HWND) -> u32 {
    unsafe { GetWindowThreadProcessId(window, core::ptr::null_mut()) }
}

/// The whole window something is in.
pub fn top_of(window: HWND) -> HWND {
    const ROOT: u32 = 2;
    unsafe { GetAncestor(window, ROOT) }
}

/// Everything inside a window, or all the windows on the desktop that belong to this program.
pub fn windows_in(parent: Option<HWND>) -> Vec<HWND> {
    unsafe extern "system" fn each(window: HWND, list: LPARAM) -> BOOL {
        unsafe { (*(list as *mut Vec<HWND>)).push(window) };
        true.into()
    }
    let mut list = Vec::new();
    unsafe {
        match parent {
            Some(parent) => _ = EnumChildWindows(parent, Some(each), &mut list as *mut _ as LPARAM),
            None => {
                let _ = EnumWindows(Some(each), &mut list as *mut _ as LPARAM);
                list.retain(|&window| {
                    let mut process = 0;
                    GetWindowThreadProcessId(window, &mut process);
                    process == GetCurrentProcessId()
                });
            }
        }
    }
    list
}
