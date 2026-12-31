//! Glass for the Settings app. It's made of the same parts as the pop-ups, so it gets the same kind of helper. That can
//! only be done while Settings is open, so this waits until you open it.

use super::look::{Glass, WindowLook};
use crate::taskbar::{
    helper::Line,
    look::to_byte,
    notes::{self, Notes, style},
    styler::{find_program, is_supported},
};
use std::{
    cell::RefCell,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    thread::{self, JoinHandle},
    time::Duration,
};

enum Job {
    Apply(notes::Popup),
    Opened,
    Stop,
}

const SETTINGS: &str = "SystemSettings.exe";
/// Settings needs a moment before it can have a helper.
const TRY_EVERY: Duration = Duration::from_millis(250);
const MOST_TRIES: u32 = 20;

pub struct SettingsStyler {
    jobs: Sender<Job>,
    thread: RefCell<Option<JoinHandle<()>>>,
}

impl SettingsStyler {
    pub fn start() -> Self {
        let (jobs, inbox) = channel();
        let thread = thread::Builder::new().name("settings".into()).spawn(move || Worker::default().run(inbox)).ok();
        Self { jobs, thread: RefCell::new(thread) }
    }

    /// One that does nothing.
    #[cfg(feature = "film")]
    pub fn pretend() -> Self {
        Self { jobs: channel().0, thread: RefCell::new(None) }
    }

    pub fn apply(&self, look: &WindowLook) {
        let _ = self.jobs.send(Job::Apply(for_settings(look)));
    }

    /// Call this when a window came to the front that could be Settings.
    pub fn opened(&self) {
        let _ = self.jobs.send(Job::Opened);
    }

    /// Puts the normal Settings back.
    pub fn stop(&self) {
        let _ = self.jobs.send(Job::Stop);
        if let Some(thread) = self.thread.borrow_mut().take() {
            let _ = thread.join();
        }
    }
}

impl Drop for SettingsStyler {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Settings has mica already, so there's nothing to do for that.
fn for_settings(look: &WindowLook) -> notes::Popup {
    let style = match look.glass {
        _ if !look.settings_app => style::NORMAL,
        Glass::Normal | Glass::Mica => style::NORMAL,
        Glass::Clear => style::CLEAR,
        Glass::Blur | Glass::Deep => style::BLUR,
        Glass::Solid => style::SOLID,
    };
    if style == style::NORMAL {
        return Default::default();
    }
    let c = look.color;
    let cover = if look.glass == Glass::Deep { 35 } else { 0 };
    notes::Popup { style, color: u32::from_be_bytes([to_byte(look.strength()), c.r, c.g, c.b]), cover, ..Default::default() }
}

#[derive(Default)]
struct Worker {
    look: notes::Popup,
    line: Option<Line<Notes>>,
    tries: u32,
}

impl Worker {
    fn run(mut self, inbox: Receiver<Job>) {
        loop {
            let job = if self.tries == 0 { inbox.recv().map_err(|_| RecvTimeoutError::Disconnected) } else { inbox.recv_timeout(TRY_EVERY) };
            match job {
                Ok(Job::Apply(look)) => {
                    self.look = look;
                    self.tries = 1; // it's probably closed now
                    self.draw();
                }
                Ok(Job::Opened) => {
                    self.tries = MOST_TRIES;
                    self.draw();
                }
                Err(RecvTimeoutError::Timeout) => self.draw(),
                Ok(Job::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        self.look = Default::default();
        self.draw();
    }

    fn draw(&mut self) {
        let look = notes::Look { popup: self.look, ..Default::default() };
        if look.is_normal() || !is_supported() {
            // It hears this right away, or as soon as it wakes up.
            if let Some(mut line) = self.line.take() {
                let request = line.ask(&look);
                line.wait(request, Duration::from_secs(1));
            }
            self.tries = 0;
            return;
        }
        self.tries = self.tries.saturating_sub(1);
        let Some(process) = find_program(SETTINGS) else {
            self.line = None;
            return;
        };
        if let Some(line) = self.line.as_mut().filter(|line| line.process == process && line.is_there()) {
            line.ask(&look);
            self.tries = 0;
            return;
        }
        let Ok(mut line) = Line::<Notes>::open(process) else { return };
        line.ask(&look);
        if line.start() {
            self.line = Some(line);
            self.tries = 0;
        }
    }
}
