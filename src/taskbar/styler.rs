//! Changes the real taskbar, on every screen, and puts the look back when Windows makes a new one.
//! It works on a thread of its own, so the window never has to wait for it.

use super::{
    helper::Line,
    look::{Corner, Look, Popups, for_helper, for_popups},
    notes,
    place::{Edge, Place},
};
use crate::{
    extras::music::{Music, Track},
    setup, system,
};
use std::{
    cell::RefCell,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND},
        System::Diagnostics::ToolHelp::*,
        UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId},
    },
    core::*,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Normal,
    Working,
    On,
    Failed,
    /// Explorer kept closing, and we might be the reason
    StoppedToBeSafe,
}

/// What the thread tells the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum News {
    State(State),
    /// The taskbar was asked to move. True if it did.
    Moved(bool),
    /// Glowbar was open too. It does the same things, so only one of the two can have the taskbar.
    ClosedGlowbar,
}

enum Job {
    Apply { look: Look, corner: Corner, music: Music, place: Option<Place> },
    /// There's another song, or none
    Song(Option<Track>),
    /// The screens changed, or Windows made a new taskbar
    Check { is_new: bool },
    /// One of the pop-ups just came to the front
    Popup(u32),
    Stop,
}

/// Blurred glass and this kind of taskbar arrived in this version of Windows 11.
pub fn is_supported() -> bool {
    system::windows_version() >= 22621
}

pub struct Styler {
    jobs: Sender<Job>,
    thread: RefCell<Option<JoinHandle<()>>>,
}

impl Styler {
    /// `tell` runs on the other thread. Clicks on the song's buttons go to `clicks`, which is a window.
    pub fn start(clicks: isize, tell: impl Fn(News) + Send + 'static) -> Self {
        let (jobs, inbox) = channel();
        let thread = thread::Builder::new().name("taskbar".into()).spawn(move || Worker::new(clicks, tell).run(inbox)).ok();
        Self { jobs, thread: RefCell::new(thread) }
    }

    /// One that does nothing.
    #[cfg(feature = "film")]
    pub fn pretend() -> Self {
        Self { jobs: channel().0, thread: RefCell::new(None) }
    }

    /// Changes the taskbar. With a place, it moves first.
    pub fn apply(&self, look: Look, corner: Corner, music: Music, place: Option<Place>) {
        let _ = self.jobs.send(Job::Apply { look, corner, music, place });
    }

    pub fn song(&self, song: Option<Track>) {
        let _ = self.jobs.send(Job::Song(song));
    }

    pub fn check(&self, is_new: bool) {
        let _ = self.jobs.send(Job::Check { is_new });
    }

    pub fn popup_opened(&self, process: u32) {
        let _ = self.jobs.send(Job::Popup(process));
    }

    /// Puts the normal Windows taskbar back, and waits until that's done.
    pub fn stop(&self) {
        let _ = self.jobs.send(Job::Stop);
        if let Some(thread) = self.thread.borrow_mut().take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Styler {
    fn drop(&mut self) {
        self.stop();
    }
}

const MOST_TRIES: u32 = 5;
const MOST_RESTARTS: usize = 3;
const RESTARTS_WITHIN: Duration = Duration::from_secs(300);
const CHECK_EVERY: Duration = Duration::from_secs(2);

/// Quick settings. This one never sleeps, so it can be ready before you open it.
const QUICK_SETTINGS: &str = "ShellHost.exe";
const NOTIFICATIONS: &str = "ShellExperienceHost.exe"; // and the calendar
const START: &str = "StartMenuExperienceHost.exe";
/// Has the panel you get when you type in Start. It can be in front for Start too, because you can type straight away.
const SEARCH: &str = "SearchHost.exe";

/// The programs that draw the pop-up, if this window is in front because of one that you want to change.
pub fn popups_behind(window: isize, corner: &Corner) -> Vec<u32> {
    let popups = Popups { quick_settings: corner.popups.quick_settings || corner.quick.is_on(), ..corner.popups };
    let process = process_of(window);
    let Some(name) = system::program_name(process) else { return Vec::new() };
    let is = |other: &str| name.eq_ignore_ascii_case(other);
    if is(SEARCH) || is(START) {
        return if popups.start { [START, SEARCH].into_iter().filter_map(find_program).collect() } else { Vec::new() };
    }
    let is_wanted = is(QUICK_SETTINGS) && popups.quick_settings || is(NOTIFICATIONS) && popups.notifications;
    is_wanted.then_some(process).into_iter().collect()
}

struct Worker<T: Fn(News)> {
    tell: T,
    is_supported: bool,
    state: State,
    look: Look,
    corner: Corner,
    music: Music,
    song: Option<Track>,
    clicks: isize,
    /// The taskbars we drew on, and the side they were on
    bars: Vec<isize>,
    edge: Edge,
    explorer: Option<Line>,
    popups: Vec<Line>,
    tries: u32,
    is_drawn: bool,
    looks_again: bool,
    restarts: Vec<Instant>,
}

impl<T: Fn(News)> Worker<T> {
    fn new(clicks: isize, tell: T) -> Self {
        Self {
            tell,
            is_supported: is_supported(),
            state: State::Normal,
            look: Look::NORMAL,
            corner: Corner::NORMAL,
            music: Music::default(),
            song: None,
            clicks,
            bars: Vec::new(),
            edge: Edge::Bottom,
            explorer: None,
            popups: Vec::new(),
            tries: 0,
            is_drawn: true,
            looks_again: false,
            restarts: Vec::new(),
        }
    }

    fn run(mut self, inbox: Receiver<Job>) {
        loop {
            // Looks every two seconds whether Windows made a new taskbar, or moved it, without telling us.
            let job = if self.is_normal() || matches!(self.state, State::Failed | State::StoppedToBeSafe) {
                inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
            } else {
                inbox.recv_timeout(CHECK_EVERY)
            };
            match job {
                Ok(Job::Apply { look, corner, music, place }) => {
                    if let Some(place) = place {
                        (self.tell)(News::Moved(place.apply()));
                    }
                    if self.state == State::StoppedToBeSafe {
                        self.restarts.clear(); // you asked for it, so try again
                    }
                    (self.look, self.corner, self.music) = (look, corner, music);
                    (self.tries, self.is_drawn) = (0, false);
                    self.draw();
                    self.draw_popups();
                }
                Ok(Job::Check { is_new }) => {
                    self.is_drawn &= !is_new;
                    self.check();
                }
                Ok(Job::Song(song)) => {
                    self.song = song;
                    if self.music.is_on && !matches!(self.state, State::Failed | State::StoppedToBeSafe) {
                        (self.tries, self.is_drawn) = (0, false);
                        self.draw();
                    }
                }
                Ok(Job::Popup(process)) => self.draw_popup(process),
                Err(RecvTimeoutError::Timeout) => self.check(),
                Ok(Job::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        (self.look, self.corner, self.music) = (Look::NORMAL, Corner::NORMAL, Music::default());
        self.draw();
        self.draw_popups();
    }

    fn is_normal(&self) -> bool {
        self.for_helper().is_normal()
    }

    fn for_helper(&self) -> notes::Look {
        for_helper(&self.look, &self.corner, &self.music, self.song.as_ref(), self.edge as i32)
    }

    /// Two programs that change the same taskbar undo each other's work all the time.
    fn make_room(&mut self) {
        if setup::close_glowbar() {
            (self.tell)(News::ClosedGlowbar);
            self.looks_again = true;
        }
    }

    fn report(&mut self, state: State) {
        self.state = state;
        (self.tell)(News::State(state));
    }

    fn draw(&mut self) {
        if self.is_normal() {
            if let Some(line) = &mut self.explorer {
                let request = line.ask(&Default::default());
                line.wait(request, Duration::from_secs(9));
            }
            self.is_drawn = true;
            self.explorer = None;
            self.report(State::Normal);
            return;
        }
        if !self.is_supported {
            self.report(State::Failed);
            return;
        }
        self.make_room();
        self.bars = find_bars();
        let Some(&main) = self.bars.first() else { return }; // Explorer is restarting. We try again soon.
        let explorer = process_of(main);
        self.edge = Edge::now();
        if !self.is_drawn && self.state != State::On {
            self.report(State::Working);
        }

        self.tries += 1;
        if self.explorer.as_ref().is_none_or(|line| line.process != explorer) {
            self.explorer = Line::open(explorer).ok();
        }
        let look = self.for_helper();
        let song = self.song.as_ref().filter(|_| self.music.is_on).map(|song| notes::Song {
            title: song.title.clone(),
            artist: song.artist.clone(),
            cover: song.cover.as_ref().map(|path| path.display().to_string()).unwrap_or_default(),
            // A note for the parts without words
            lyric: song.lyrics.as_ref().map_or(String::new(), |_| song.sung().map(|v| v.text.clone()).filter(|t| !t.is_empty()).unwrap_or("\u{266A}".into())),
        });
        let clicks = self.clicks;
        let looks_again = std::mem::take(&mut self.looks_again);
        let reached = self.explorer.as_mut().and_then(|line| {
            let was_there = line.is_there();
            if looks_again && was_there {
                line.look_again();
            }
            if let Some(song) = &song {
                line.write_song(song);
                line.clicks_go_to(clicks);
            }
            let request = line.ask(&look);
            if !was_there && !line.start() {
                return None;
            }
            line.wait(request, Duration::from_secs(9))
        });
        let reached = reached.unwrap_or(0) as usize;
        let is_last_try = self.tries >= MOST_TRIES;
        if reached >= self.bars.len() || reached > 0 && is_last_try {
            (self.is_drawn, self.tries) = (true, 0);
            self.report(State::On);
        } else if is_last_try {
            self.report(State::Failed);
        } else {
            // The helper can be too early: after a restart, Explorer may not have drawn the taskbar yet.
            self.looks_again = true;
        }
    }

    fn check(&mut self) {
        if self.is_normal() || self.state == State::StoppedToBeSafe {
            return;
        }
        let bars = find_bars();
        let Some(&main) = bars.first() else { return };
        if setup::is_glowbar_open() {
            (self.is_drawn, self.tries) = (false, 0);
        }
        if self.explorer.as_ref().is_some_and(|line| line.process != process_of(main)) {
            self.explorer = None;
            (self.is_drawn, self.looks_again, self.tries) = (false, false, 0);
            // If Explorer keeps closing, leave the taskbar alone until someone clicks Apply again.
            self.restarts.retain(|at| at.elapsed() < RESTARTS_WITHIN);
            self.restarts.push(Instant::now());
            if self.restarts.len() >= MOST_RESTARTS {
                self.report(State::StoppedToBeSafe);
                return;
            }
        } else if self.is_drawn && bars == self.bars && Edge::now() == self.edge {
            return;
        }
        self.draw();
    }

    // ---- Pop-ups ----

    fn wants_popups(&self) -> bool {
        self.is_supported && (self.corner.popups.is_on() || self.corner.quick.is_on())
    }

    fn popup_look(&self) -> notes::Look {
        notes::Look { popup: for_popups(&self.corner.popups, &self.look), quick: self.corner.quick.note(), ..Default::default() }
    }

    fn draw_popups(&mut self) {
        let wants = self.wants_popups();
        let look = if wants { self.popup_look() } else { Default::default() };
        for line in &mut self.popups {
            // Start and the notification center sleep while they're closed. They hear this when they open.
            line.ask(&look);
        }
        if !wants {
            self.popups.clear();
        } else if (self.corner.popups.is_on() && self.corner.popups.quick_settings || self.corner.quick.is_on())
            && let Some(process) = find_program(QUICK_SETTINGS)
        {
            self.draw_popup(process);
        }
    }

    fn draw_popup(&mut self, process: u32) {
        if !self.wants_popups() {
            return;
        }
        let look = self.popup_look();
        if let Some(line) = self.popups.iter_mut().find(|line| line.process == process && line.is_there()) {
            line.ask(&look); // it draws again, in case Windows made something new
            return;
        }
        self.popups.retain(|line| line.process != process);
        let Ok(mut line) = Line::<notes::Notes>::open(process) else { return };
        line.ask(&look);
        if line.start() {
            self.popups.push(line);
        }
    }
}

/// The main taskbar first, then the ones on your other screens.
fn find_bars() -> Vec<isize> {
    // For tests: a window that stands in for the taskbar
    #[cfg(feature = "film")]
    if let Some(window) = std::env::var("GLOWUI_STAND_IN").ok().and_then(|w| w.parse::<isize>().ok()) {
        let is_there = unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(HWND(window as _))) }.as_bool();
        return if is_there { vec![window] } else { Vec::new() };
    }
    let next = |after: Option<HWND>, kind: PCWSTR| unsafe { FindWindowExW(None, after, kind, None) }.ok();
    let Some(main) = next(None, w!("Shell_TrayWnd")) else { return Vec::new() };
    let others = std::iter::successors(next(None, w!("Shell_SecondaryTrayWnd")), |&after| next(Some(after), w!("Shell_SecondaryTrayWnd")));
    std::iter::once(main).chain(others).map(|window| window.0 as isize).collect()
}

pub fn process_of(window: isize) -> u32 {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(HWND(window as _), Some(&mut process)) };
    process
}

pub fn find_program(name: &str) -> Option<u32> {
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = None;
        let mut more = Process32FirstW(list, &mut entry).is_ok();
        while more && found.is_none() {
            let end = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..end]).eq_ignore_ascii_case(name) {
                found = Some(entry.th32ProcessID);
            }
            more = Process32NextW(list, &mut entry).is_ok();
        }
        let _ = CloseHandle(list);
        found
    }
}
