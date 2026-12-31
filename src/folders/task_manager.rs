//! Glass for Task Manager. It's like the one for Settings: it can only be done while Task Manager is open, so this
//! waits until you open it. But Windows guards Task Manager, so this needs your permission first (see `permission`).

use super::{look::WindowLook, permission::{self, Problem}};
use crate::taskbar::{
    helper::{self, Line},
    notes::{TaskLook, TaskNotes, glass},
    styler::{is_supported, process_of},
};
use std::{
    cell::RefCell,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    thread::{self, JoinHandle},
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::HWND,
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
        UI::WindowsAndMessaging::FindWindowW,
    },
    core::*,
};

/// How it's going, for the main window
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Permission {
    /// There's nothing to say about it.
    #[default]
    Fine,
    /// Windows is asking you right now
    Asking,
    /// It's on, but you haven't said yes yet
    Missing,
    /// You said no
    Declined,
    Failed,
}

impl Permission {
    pub const ALL: [Permission; 5] = [Permission::Fine, Permission::Asking, Permission::Missing, Permission::Declined, Permission::Failed];
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TaskNews {
    pub permission: Permission,
    /// GlowUI may reach Task Manager, because you said yes or because nobody has to.
    pub is_free: bool,
    /// You said yes, so you can take that back.
    pub is_given: bool,
}

enum Job {
    Apply { look: TaskLook, may_ask: bool },
    Opened,
    TakeBack,
    Stop,
}

const TRY_EVERY: Duration = Duration::from_millis(400);
const MOST_TRIES: u32 = 5;
/// Starting the copy that may reach Task Manager takes Windows a moment, more so on a busy PC.
const ARRIVES_WITHIN: Duration = Duration::from_secs(10);

pub struct TaskStyler {
    jobs: Sender<Job>,
    thread: RefCell<Option<JoinHandle<()>>>,
}

impl TaskStyler {
    /// `tell` runs on the other thread.
    pub fn start(tell: impl Fn(TaskNews) + Send + 'static) -> Self {
        let (jobs, inbox) = channel();
        let thread = thread::Builder::new().name("tasks".into()).spawn(move || Worker::new(tell).run(inbox)).ok();
        Self { jobs, thread: RefCell::new(thread) }
    }

    /// One that does nothing.
    #[cfg(feature = "film")]
    pub fn pretend() -> Self {
        Self { jobs: channel().0, thread: RefCell::new(None) }
    }

    /// Windows only asks for permission if you just clicked something, never when GlowUI starts.
    pub fn apply(&self, look: &WindowLook, may_ask: bool) {
        let _ = self.jobs.send(Job::Apply { look: for_tasks(look), may_ask });
    }

    /// Call this when Task Manager came to the front.
    pub fn opened(&self) {
        let _ = self.jobs.send(Job::Opened);
    }

    pub fn take_back(&self) {
        let _ = self.jobs.send(Job::TakeBack);
    }

    /// Puts the normal Task Manager back.
    pub fn stop(&self) {
        let _ = self.jobs.send(Job::Stop);
        if let Some(thread) = self.thread.borrow_mut().take() {
            let _ = thread.join();
        }
    }
}

impl Drop for TaskStyler {
    fn drop(&mut self) {
        self.stop();
    }
}

pub const CLASS: &str = "TaskManagerWindow";

pub fn find_window() -> Option<HWND> {
    unsafe { FindWindowW(&HSTRING::from(CLASS), None).ok().filter(|w| !w.is_invalid()) }
}

fn for_tasks(look: &WindowLook) -> TaskLook {
    let all = super::look::for_helper(look, &Default::default());
    if look.task_manager && all.glass != glass::NONE { TaskLook { glass: all.glass, color: all.color } } else { TaskLook::default() }
}

struct Worker<T: Fn(TaskNews)> {
    tell: T,
    news: TaskNews,
    look: TaskLook,
    line: Option<Line<TaskNotes>>,
    /// How often to look for its window again
    tries: u32,
    /// One we couldn't reach. It's no use trying that again and again.
    lost: Option<u32>,
}

impl<T: Fn(TaskNews)> Worker<T> {
    fn new(tell: T) -> Self {
        Self { tell, news: TaskNews::default(), look: TaskLook::default(), line: None, tries: 0, lost: None }
    }

    fn run(mut self, inbox: Receiver<Job>) {
        unsafe { _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        self.look_around();
        loop {
            let job = if self.tries == 0 { inbox.recv().map_err(|_| RecvTimeoutError::Disconnected) } else { inbox.recv_timeout(TRY_EVERY) };
            match job {
                Ok(Job::Apply { look, may_ask }) => {
                    self.look = look;
                    if may_ask {
                        self.lost = None;
                    }
                    self.get_permission(may_ask);
                    self.tries = 1; // it's probably closed now
                    self.draw();
                }
                Ok(Job::Opened) => {
                    self.tries = MOST_TRIES;
                    self.draw();
                }
                Ok(Job::TakeBack) => {
                    self.look = TaskLook::default();
                    self.draw();
                    let done = permission::take_back();
                    self.look_around();
                    self.report(if done == Err(Problem::Failed) { Permission::Failed } else { Permission::Fine });
                }
                Err(RecvTimeoutError::Timeout) => self.draw(),
                Ok(Job::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        self.look = TaskLook::default();
        self.draw();
    }

    fn report(&mut self, permission: Permission) {
        self.news.permission = permission;
        (self.tell)(self.news);
    }

    fn look_around(&mut self) {
        let is_given = permission::is_given();
        (self.news.is_given, self.news.is_free) = (is_given, is_given || !permission::is_needed());
        self.report(self.news.permission);
    }

    fn get_permission(&mut self, may_ask: bool) {
        if self.look == TaskLook::default() {
            return self.report(Permission::Fine);
        }
        if self.news.is_free {
            return self.report(Permission::Fine);
        }
        if !may_ask {
            return self.report(Permission::Missing);
        }
        self.report(Permission::Asking);
        let answer = permission::ask();
        self.look_around();
        self.report(match answer {
            Ok(()) if self.news.is_free => Permission::Fine,
            Err(Problem::Declined) => Permission::Declined,
            _ => Permission::Failed,
        });
        if !self.news.is_free {
            self.look = TaskLook::default();
        }
    }

    fn draw(&mut self) {
        if self.look == TaskLook::default() || !self.news.is_free || !is_supported() {
            if let Some(mut line) = self.line.take() {
                let request = line.ask(&TaskLook::default());
                line.wait(request, Duration::from_secs(2));
            }
            self.tries = 0;
            return;
        }
        self.tries = self.tries.saturating_sub(1);
        let Some(window) = find_window() else {
            self.line = None;
            return;
        };
        let process = process_of(window.0 as isize);
        if let Some(line) = self.line.as_mut().filter(|line| line.process == process && line.is_there()) {
            line.ask(&self.look);
            self.tries = 0;
            return;
        }
        if self.lost == Some(process) {
            self.tries = 0;
            return;
        }
        // The notes have to be there first, so they belong to you instead of the administrator.
        let Ok(mut line) = Line::<TaskNotes>::open(process) else { return };
        line.ask(&self.look);
        let arrived = line.is_there()
            || if self.news.is_given {
                permission::use_it().is_ok() && line.arrives(ARRIVES_WITHIN)
            } else {
                helper::file().is_some_and(|file| line.start_with(window, file))
            };
        self.tries = 0;
        if arrived {
            self.line = Some(line);
        } else {
            self.lost = Some(process);
        }
    }
}
