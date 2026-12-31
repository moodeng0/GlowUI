//! Changes the windows of File Explorer, and those that open later. It works on a thread of its own, the same as the
//! one for the taskbar.

use crate::{
    system,
    taskbar::{helper::Line, notes::{FolderLook, FolderNotes}, styler::{State, is_supported, process_of}},
};
use std::{
    cell::RefCell,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM},
        UI::WindowsAndMessaging::*,
    },
    core::*,
};

enum Job {
    Apply(FolderLook),
    /// Windows started Explorer again, or a window came to the front that may belong to another copy of it
    Check,
    Stop,
}

pub struct FolderStyler {
    jobs: Sender<Job>,
    thread: RefCell<Option<JoinHandle<()>>>,
}

impl FolderStyler {
    /// `tell` runs on the other thread.
    pub fn start(tell: impl Fn(State) + Send + 'static) -> Self {
        let (jobs, inbox) = channel();
        let thread = thread::Builder::new().name("folders".into()).spawn(move || Worker::new(tell).run(inbox)).ok();
        Self { jobs, thread: RefCell::new(thread) }
    }

    /// One that does nothing.
    #[cfg(feature = "film")]
    pub fn pretend() -> Self {
        Self { jobs: channel().0, thread: RefCell::new(None) }
    }

    pub fn apply(&self, look: FolderLook) {
        let _ = self.jobs.send(Job::Apply(look));
    }

    pub fn check(&self) {
        let _ = self.jobs.send(Job::Check);
    }

    /// Puts the normal windows back, and waits until that's done.
    pub fn stop(&self) {
        let _ = self.jobs.send(Job::Stop);
        if let Some(thread) = self.thread.borrow_mut().take() {
            let _ = thread.join();
        }
    }
}

impl Drop for FolderStyler {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The window that shows how far copying is, and asks about files that are there already
const COPYING: &str = "OperationStatusWindow";

/// True for a window that could have a helper of its own to reach.
pub fn is_explorers(window: isize) -> bool {
    let class = class(HWND(window as _));
    if !matches!(class.as_str(), "CabinetWClass" | "#32770" | COPYING) {
        return false;
    }
    // Explorer lets a small program do the copying sometimes, so closing a folder doesn't stop it.
    system::program_name(process_of(window)).is_some_and(|name| name.eq_ignore_ascii_case("explorer.exe") || class == COPYING && name.eq_ignore_ascii_case("rundll32.exe"))
}

const MOST_RESTARTS: usize = 3;
const RESTARTS_WITHIN: Duration = Duration::from_secs(300);
const ANSWERS_WITHIN: Duration = Duration::from_secs(6);
const CHECK_EVERY: Duration = Duration::from_secs(5);

struct Worker<T: Fn(State)> {
    tell: T,
    state: State,
    look: FolderLook,
    /// One for every running copy of Explorer. Folders can have a copy of their own.
    lines: Vec<Line<FolderNotes>>,
    restarts: Vec<Instant>,
}

impl<T: Fn(State)> Worker<T> {
    fn new(tell: T) -> Self {
        Self { tell, state: State::Normal, look: FolderLook::default(), lines: Vec::new(), restarts: Vec::new() }
    }

    fn run(mut self, inbox: Receiver<Job>) {
        loop {
            let job = if self.look.is_normal() || matches!(self.state, State::Failed | State::StoppedToBeSafe) {
                inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
            } else {
                inbox.recv_timeout(CHECK_EVERY)
            };
            match job {
                Ok(Job::Apply(look)) => {
                    if self.state == State::StoppedToBeSafe {
                        self.restarts.clear(); // you asked for it, so try again
                    }
                    self.look = look;
                    self.report(if look.is_normal() { State::Normal } else { State::Working });
                    self.draw(true);
                }
                Ok(Job::Check) | Err(RecvTimeoutError::Timeout) => {
                    if !self.look.is_normal() && self.state != State::StoppedToBeSafe {
                        self.draw(false);
                    }
                }
                Ok(Job::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        self.look = FolderLook::default();
        self.draw(true);
    }

    fn report(&mut self, state: State) {
        if self.state != state {
            self.state = state;
            (self.tell)(state);
        }
    }

    /// Reaches every Explorer that doesn't have a helper yet, and asks the others again if there's something new.
    fn draw(&mut self, is_new: bool) {
        let windows = find_windows();
        let mut processes: Vec<(u32, HWND)> = Vec::new();
        for window in windows {
            let process = process_of(window.0 as isize);
            if !processes.iter().any(|(p, _)| *p == process) {
                processes.push((process, window));
            }
        }
        let before = self.lines.len();
        self.lines.retain(|line| processes.iter().any(|(p, _)| *p == line.process) || is_running(line.process));
        if self.lines.len() < before && self.main_is_gone() {
            // If Explorer keeps closing, we might be the reason. Then leave it alone until someone clicks Apply again.
            self.restarts.retain(|at| at.elapsed() < RESTARTS_WITHIN);
            self.restarts.push(Instant::now());
            if self.restarts.len() >= MOST_RESTARTS {
                self.report(State::StoppedToBeSafe);
                return;
            }
        }
        if self.look.is_normal() {
            for line in &mut self.lines {
                let request = line.ask(&self.look);
                line.wait(request, ANSWERS_WITHIN);
            }
            self.lines.clear();
            self.report(State::Normal);
            return;
        }
        if !is_supported() {
            self.report(State::Failed);
            return;
        }
        let mut works = true;
        for (process, window) in processes {
            match self.lines.iter_mut().find(|line| line.process == process) {
                Some(line) if is_new => {
                    let request = line.ask(&self.look);
                    works &= line.wait(request, ANSWERS_WITHIN).is_some();
                }
                Some(_) => {}
                None => works &= self.reach(process, window),
            }
        }
        self.report(if works { State::On } else { State::Failed });
    }

    fn reach(&mut self, process: u32, window: HWND) -> bool {
        let Ok(mut line) = Line::<FolderNotes>::open(process) else { return false };
        let request = line.ask(&self.look);
        let works = line.start(window) && line.wait(request, ANSWERS_WITHIN).is_some();
        if works {
            self.lines.push(line);
        }
        works
    }

    /// The copy of Explorer that has the desktop is the one that matters. The others close all the time.
    fn main_is_gone(&self) -> bool {
        let main = unsafe { GetShellWindow() };
        !self.lines.iter().any(|line| line.process == process_of(main.0 as isize))
    }
}

fn is_running(process: u32) -> bool {
    system::program_name(process).is_some()
}

fn class(window: HWND) -> String {
    let mut name = [0u16; 64];
    let length = unsafe { GetClassNameW(window, &mut name) } as usize;
    String::from_utf16_lossy(&name[..length])
}

/// One window of every copy of Explorer. The desktop comes first, because that copy makes all new folder windows.
fn find_windows() -> Vec<HWND> {
    unsafe extern "system" fn each(window: HWND, list: LPARAM) -> BOOL {
        if matches!(class(window).as_str(), "CabinetWClass" | COPYING) {
            unsafe { (*(list.0 as *mut Vec<HWND>)).push(window) };
        }
        true.into()
    }
    // For tests: leave the desktop alone, and only use the folder windows of one program.
    #[cfg(feature = "film")]
    if let Some(process) = std::env::var("GLOWUI_FOLDERS_OF").ok().and_then(|p| p.parse::<u32>().ok()) {
        let mut list = Vec::new();
        unsafe { _ = EnumWindows(Some(each), LPARAM(&mut list as *mut _ as isize)) };
        list.retain(|w: &HWND| process_of(w.0 as isize) == process);
        return list;
    }
    let mut list = Vec::new();
    unsafe {
        let desktop = GetShellWindow();
        if !desktop.is_invalid() {
            list.push(desktop);
        }
        let _ = EnumWindows(Some(each), LPARAM(&mut list as *mut _ as isize));
    }
    list.retain(|w| is_explorers(w.0 as isize) || *w == unsafe { GetShellWindow() });
    list
}
