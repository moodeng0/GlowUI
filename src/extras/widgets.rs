//! Which widgets are on your desktop, and what they need to know.

use crate::{
    system::Monitor,
    taskbar::look::{Face, as_hex},
    ui::paint::{Color, rgb},
};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{FILETIME, RECT},
        NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp},
        Storage::FileSystem::*,
        System::{SystemInformation::*, Threading::GetSystemTimes},
    },
    core::*,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Clock,
    Music,
    Calendar,
    Computer,
    ToDo,
    /// Goes online for the words
    Lyrics,
    /// Goes online too
    Weather,
    Notes,
    Timer,
    Photos,
    Speed,
    Disks,
}

impl Kind {
    pub const ALL: [(Kind, &str, &str); 12] = [
        (Kind::Clock, "Clock", "Four kinds of clocks"),
        (Kind::Music, "Now playing", "Your song, with buttons"),
        (Kind::Lyrics, "Lyrics", "Sing along with your song"),
        (Kind::Weather, "Weather", "For your town"),
        (Kind::Calendar, "Calendar", "This month"),
        (Kind::Photos, "Photos", "Your own pictures"),
        (Kind::ToDo, "To do", "A short list you can type in"),
        (Kind::Notes, "Notes", "Write down anything"),
        (Kind::Timer, "Timer", "Counts down and rings"),
        (Kind::Computer, "This PC", "Processor, memory and disk"),
        (Kind::Speed, "Internet", "How fast it is right now"),
        (Kind::Disks, "Disks", "How full they are"),
    ];

    /// How big it is at the normal size
    pub fn size(self, look: &Widgets) -> (f32, f32) {
        match self {
            Kind::Clock => match look.clock.dial {
                Dial::Digital => (260.0, 120.0),
                Dial::Hands | Dial::Ring => (190.0, 190.0),
                Dial::Tall => (150.0, 216.0),
            },
            Kind::Music => (320.0, 112.0),
            Kind::Calendar => (240.0, 246.0),
            Kind::Computer => (240.0, 144.0),
            Kind::ToDo => (240.0, 232.0),
            Kind::Lyrics => (430.0, 186.0),
            Kind::Weather => (270.0, 176.0),
            Kind::Notes => (240.0, 200.0),
            Kind::Timer => (190.0, 214.0),
            Kind::Photos => (280.0, 190.0),
            Kind::Speed => (240.0, 132.0),
            Kind::Disks => (240.0, 50.0 + 42.0 * disks().len().clamp(1, MOST_DISKS) as f32),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Widget {
    pub kind: Kind,
    /// Where it is on the screen. Nothing until you've moved it.
    #[serde(default)]
    pub place: Option<(i32, i32)>,
}

/// The kinds of clocks for your desktop
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dial {
    #[default]
    Digital,
    Hands,
    /// Hours above minutes
    Tall,
    /// A ring around it that fills up every minute
    Ring,
}

impl Dial {
    pub const ALL: [(Dial, &str); 4] = [(Dial::Digital, "Digital"), (Dial::Hands, "Hands"), (Dial::Tall, "Tall"), (Dial::Ring, "Ring")];
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct ClockWidget {
    pub dial: Dial,
    pub face: Face,
    pub shows_seconds: bool,
    pub shows_date: bool,
}

impl Default for ClockWidget {
    fn default() -> Self {
        Self { dial: Dial::Digital, face: Face::NORMAL, shows_seconds: false, shows_date: true }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Widgets {
    /// The ones that are on
    pub list: Vec<Widget>,
    #[serde(with = "as_hex")]
    pub color: Color,
    /// How much of the color to mix in, from 0 to 1
    pub tint: f64,
    /// Blurs what's behind them
    pub blurs: bool,
    /// 1 is normal
    pub size: f64,
    /// Can't be moved by accident
    pub is_locked: bool,
    /// Rings, bars and everything else that stands out goes from one of these to the other.
    #[serde(with = "as_hex")]
    pub accent: Color,
    #[serde(with = "as_hex")]
    pub accent2: Color,
    pub clock: ClockWidget,
    /// For the weather
    pub town: String,
    pub is_fahrenheit: bool,
    pub photos: Vec<PathBuf>,
    /// Where new ones go, counted from the main screen
    pub screen: usize,
    /// The same ones on all of your screens
    pub is_everywhere: bool,
}

pub const SIZE: (f64, f64) = (0.8, 1.6);

impl Default for Widgets {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            color: rgb(0x101826),
            tint: 0.45,
            blurs: true,
            size: 1.0,
            is_locked: false,
            accent: rgb(0x5CF0FF),
            accent2: rgb(0x5B7CFF),
            clock: ClockWidget::default(),
            town: String::new(),
            is_fahrenheit: false,
            photos: Vec::new(),
            screen: 0,
            is_everywhere: false,
        }
    }
}

impl Widgets {
    pub fn has(&self, kind: Kind) -> bool {
        self.list.iter().any(|w| w.kind == kind)
    }

    pub fn switch(&mut self, kind: Kind) {
        match self.list.iter().position(|w| w.kind == kind) {
            Some(at) => _ = self.list.remove(at),
            None => self.list.push(Widget { kind, place: None }),
        }
    }

    /// The same widgets with the same look. Where they are doesn't count, because you move them on the desktop.
    pub fn looks_like(&self, other: &Self) -> bool {
        let kinds = |w: &Self| Kind::ALL.map(|(kind, ..)| w.has(kind));
        // The look doesn't matter either while there's nothing to see.
        if self.list.is_empty() && other.list.is_empty() {
            return true;
        }
        // Your own choices for one widget only count while you have that one.
        let both = |kind: Kind, is_same: bool| !self.has(kind) || is_same;
        let shared = |w: &Self| (w.color, w.tint, w.blurs, w.size, w.is_locked, w.accent, w.accent2, w.is_everywhere, w.screen);
        kinds(self) == kinds(other)
            && shared(self) == shared(other)
            && both(Kind::Clock, self.clock == other.clock)
            && both(Kind::Weather, (self.town.trim(), self.is_fahrenheit) == (other.town.trim(), other.is_fahrenheit))
            && both(Kind::Photos, self.photos == other.photos)
    }
}

// ---- Where they are ----

/// Places for widgets you haven't moved yet: below each other, on the right side of a screen.
pub struct Places {
    room: RECT,
    scale: f32,
    x: i32,
    y: i32,
    widest: i32,
}

impl Places {
    const APART: f32 = 16.0;

    pub fn new(screen: &Monitor, size: f32) -> Self {
        let apart = (Self::APART * screen.scale) as i32;
        Self { room: screen.room, scale: screen.scale * size, x: screen.room.right - apart, y: screen.room.top + apart, widest: 0 }
    }

    pub fn next(&mut self, width: f32, height: f32) -> (i32, i32) {
        let (w, h, apart) = ((width * self.scale) as i32, (height * self.scale) as i32, (Self::APART * self.scale) as i32);
        if self.y + h > self.room.bottom && self.widest > 0 {
            self.x -= self.widest + apart;
            (self.y, self.widest) = (self.room.top + apart, 0);
        }
        let place = (self.x - w, self.y);
        self.y += h + apart;
        self.widest = self.widest.max(w);
        place
    }
}

/// The same place on another screen. That one can be bigger or smaller, so it's counted from the closest corner.
/// `size` is how big the widget is at 100%.
pub fn same_place((x, y): (i32, i32), size: (f32, f32), from: &Monitor, to: &Monitor) -> (i32, i32) {
    let one = |at: i32, size: f32, (start, end): (i32, i32), (new_start, new_end): (i32, i32)| {
        let (before, after) = (size * from.scale, size * to.scale);
        let zoom = to.scale / from.scale;
        let is_first_half = (at as f32 + before / 2.0) < (start + end) as f32 / 2.0;
        if is_first_half {
            new_start + ((at - start) as f32 * zoom).round() as i32
        } else {
            new_end - ((end - at) as f32 * zoom - before * zoom + after).round() as i32
        }
    };
    (
        one(x, size.0, (from.room.left, from.room.right), (to.room.left, to.room.right)),
        one(y, size.1, (from.room.top, from.room.bottom), (to.room.top, to.room.bottom)),
    )
}

/// The screen a place is on, or the closest one if that screen is gone.
pub fn screen_at(screens: &[Monitor], (x, y): (i32, i32)) -> usize {
    let far = |m: &Monitor| {
        let one = |at: i32, from: i32, to: i32| (from - at).max(at - to + 1).max(0) as i64;
        one(x + 8, m.all.left, m.all.right).pow(2) + one(y + 8, m.all.top, m.all.bottom).pow(2)
    };
    (0..screens.len()).min_by_key(|&i| far(&screens[i])).unwrap_or(0)
}

/// One line of the to do list
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Task {
    pub text: String,
    pub is_done: bool,
}

pub const MOST_TASKS: usize = 6;

/// How busy the PC is, every number from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Load {
    pub processor: f64,
    pub memory: f64,
    pub disk: f64,
}

/// Counts how busy the processor was since the last time it looked.
#[derive(Default)]
pub struct Meter {
    idle: u64,
    total: u64,
}

impl Meter {
    pub fn read(&mut self) -> Load {
        let whole = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
        let (mut idle, mut kernel, mut user) = Default::default();
        let mut processor = 0.0;
        if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_ok() {
            // The kernel's time has the idle time in it already.
            let (idle, total) = (whole(idle), whole(kernel) + whole(user));
            let (rest, all) = (idle.wrapping_sub(self.idle), total.wrapping_sub(self.total));
            if self.total != 0 && all > 0 {
                processor = 1.0 - (rest as f64 / all as f64).clamp(0.0, 1.0);
            }
            (self.idle, self.total) = (idle, total);
        }
        let mut memory = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        let _ = unsafe { GlobalMemoryStatusEx(&mut memory) };
        let (mut free, mut size) = (0u64, 0u64);
        let _ = unsafe { GetDiskFreeSpaceExW(w!("C:\\"), None, Some(&mut size), Some(&mut free)) };
        Load { processor, memory: memory.dwMemoryLoad as f64 / 100.0, disk: if size == 0 { 0.0 } else { 1.0 - free as f64 / size as f64 } }
    }
}

/// Counts what came in and went out over the internet.
#[derive(Default)]
pub struct Traffic {
    before: Option<(Instant, u64, u64)>,
}

impl Traffic {
    /// Bytes for every second since the last time it looked, as (in, out).
    pub fn read(&mut self) -> (f64, f64) {
        let (mut got, mut sent) = (0, 0);
        unsafe {
            let mut table = std::ptr::null_mut();
            if GetIfTable2(&mut table).is_ok() && !table.is_null() {
                let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
                // Windows lists the same card many times, once for every layer on top of it. Only the real ones count.
                const IS_REAL: u8 = 1;
                for row in rows.iter().filter(|r| r.InterfaceAndOperStatusFlags._bitfield & IS_REAL != 0 && r.OperStatus == IfOperStatusUp) {
                    got += row.InOctets;
                    sent += row.OutOctets;
                }
                FreeMibTable(table as _);
            }
        }
        let now = Instant::now();
        let speed = self.before.map_or((0.0, 0.0), |(then, old_got, old_sent)| {
            let time = (now - then).as_secs_f64().max(0.05);
            (got.saturating_sub(old_got) as f64 / time, sent.saturating_sub(old_sent) as f64 / time)
        });
        self.before = Some((now, got, sent));
        speed
    }
}

/// For example "1.4 MB/s"
pub fn speed_words(bytes: f64) -> (String, &'static str) {
    match bytes {
        b if b >= 1e6 * 99.95 => (format!("{:.0}", b / 1e6), "MB/s"),
        b if b >= 1e6 => (format!("{:.1}", b / 1e6), "MB/s"),
        b => (format!("{:.0}", b / 1e3), "KB/s"),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Disk {
    pub letter: char,
    pub name: String,
    /// From 0 to 1
    pub used: f64,
    /// In bytes
    pub free: u64,
}

pub const MOST_DISKS: usize = 5;

/// The disks inside your PC. Not the ones in a slot, because asking those can wake them up.
pub fn disks() -> Vec<Disk> {
    const FIXED: u32 = 3;
    let all = unsafe { GetLogicalDrives() };
    let look = |i: u32| {
        let letter = (b'A' + i as u8) as char;
        let path = HSTRING::from(format!("{letter}:\\"));
        unsafe {
            if GetDriveTypeW(&path) != FIXED {
                return None;
            }
            let (mut free, mut size, mut name) = (0u64, 0u64, [0u16; 64]);
            GetDiskFreeSpaceExW(&path, None, Some(&mut size), Some(&mut free)).ok()?;
            let _ = GetVolumeInformationW(&path, Some(&mut name), None, None, None, None);
            let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
            let name = String::from_utf16_lossy(&name[..end]);
            (size > 0).then(|| Disk { letter, name, used: 1.0 - free as f64 / size as f64, free })
        }
    };
    (0..26).filter(|i| all & (1 << i) != 0).filter_map(look).collect()
}

// ---- The timer ----

/// It isn't in the widget itself, because that's made again each time you change something.
pub struct Timer {
    pub length: Duration,
    /// What was left when it was stopped
    left: Duration,
    ends: Option<Instant>,
    has_rung: bool,
}

pub static TIMER: Mutex<Timer> = Mutex::new(Timer { length: Duration::from_secs(300), left: Duration::from_secs(300), ends: None, has_rung: false });

impl Timer {
    pub const MOST: u64 = 180;

    pub fn runs(&self) -> bool {
        self.ends.is_some()
    }

    pub fn left(&self) -> Duration {
        self.ends.map_or(self.left, |ends| ends.saturating_duration_since(Instant::now()))
    }

    pub fn is_done(&self) -> bool {
        self.runs() && self.left().is_zero()
    }

    /// True once, right when it's done.
    pub fn rings(&mut self) -> bool {
        self.is_done() && !std::mem::replace(&mut self.has_rung, true)
    }

    pub fn start_or_stop(&mut self) {
        self.has_rung = false;
        if self.runs() {
            let left = self.left();
            (self.ends, self.left) = (None, if left.is_zero() { self.length } else { left });
        } else {
            self.ends = Some(Instant::now() + self.left);
        }
    }

    pub fn reset(&mut self) {
        (self.ends, self.left, self.has_rung) = (None, self.length, false);
    }

    /// Makes it longer or shorter.
    pub fn add(&mut self, minutes: i64) {
        let now = (self.length.as_secs() / 60) as i64;
        self.length = Duration::from_secs((now + minutes).clamp(1, Self::MOST as i64) as u64 * 60);
        self.reset();
    }
}

/// The days of a month in rows of seven, starting on Monday or Sunday. Zero is an empty place.
pub fn month(year: i32, month: u32, starts_on_monday: bool) -> Vec<[u32; 7]> {
    let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        4 | 6 | 9 | 11 => 30,
        2 if is_leap => 29,
        2 => 28,
        _ => 31,
    };
    // Sakamoto's way to find the weekday of the first, with Sunday as 0
    const STEPS: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let first = (y + y / 4 - y / 100 + y / 400 + STEPS[month as usize - 1] + 1).rem_euclid(7) as usize;
    let first = if starts_on_monday { (first + 6) % 7 } else { first };
    let mut rows = vec![[0; 7]];
    for day in 1..=days {
        let at = first + day as usize - 1;
        if at / 7 >= rows.len() {
            rows.push([0; 7]);
        }
        rows[at / 7][at % 7] = day;
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_start_on_the_right_day() {
        // 1 December 2026 is a Tuesday, 1 February 2027 a Monday, 1 February 2032 a Sunday in a leap year.
        assert_eq!(month(2026, 12, true)[0], [0, 1, 2, 3, 4, 5, 6]);
        assert_eq!(month(2026, 12, false)[0], [0, 0, 1, 2, 3, 4, 5]);
        assert_eq!(month(2027, 2, true).len(), 4);
        assert_eq!(month(2032, 2, false).last(), Some(&[29, 0, 0, 0, 0, 0, 0]));
    }

    #[test]
    fn places_do_not_count_as_a_change() {
        let mut a = Widgets::default();
        a.switch(Kind::Clock);
        let mut b = a.clone();
        b.list[0].place = Some((10, 20));
        assert!(a.looks_like(&b));
        b.switch(Kind::Music);
        assert!(!a.looks_like(&b));
    }

    #[test]
    fn choices_only_count_for_widgets_you_have() {
        let mut a = Widgets::default();
        a.switch(Kind::Clock);
        let weather = Widgets { town: "Paris".into(), ..a.clone() };
        let hands = Widgets { clock: ClockWidget { dial: Dial::Hands, ..a.clock }, ..a.clone() };
        assert!(a.looks_like(&weather) && !a.looks_like(&hands));
    }

    fn screen(left: i32, top: i32, w: i32, h: i32, scale: f32) -> Monitor {
        let all = RECT { left, top, right: left + w, bottom: top + h };
        Monitor { all, room: RECT { bottom: all.bottom - (48.0 * scale) as i32, ..all }, scale, is_main: left == 0 && top == 0 }
    }

    #[test]
    fn widgets_go_to_the_same_corner_of_another_screen() {
        let (main, big, left) = (screen(0, 0, 1920, 1080, 1.0), screen(1920, -200, 3840, 2160, 2.0), screen(-1280, 0, 1280, 1024, 1.0));
        // 16 pixels away from the top right corner is 32 on a screen at 200%.
        let place = same_place((1920 - 16 - 260, 16), (260.0, 120.0), &main, &big);
        assert_eq!(place, (1920 + 3840 - 32 - 520, -200 + 32));
        assert_eq!(same_place(place, (260.0, 120.0), &big, &main), (1920 - 16 - 260, 16));
        assert_eq!(same_place((20, 900), (240.0, 100.0), &main, &left), (-1260, 1024 - 48 - (1032 - 900)));
        let all = [main, big, left];
        assert_eq!([(10, 10), (2500, 900), (-600, 500), (9000, 100), (-9000, 0)].map(|p| screen_at(&all, p)), [0, 1, 2, 1, 2]);
    }

    #[test]
    fn new_ones_start_on_the_screen_you_picked() {
        let mut places = Places::new(&screen(1920, 0, 1920, 1080, 1.0), 1.0);
        assert_eq!(places.next(260.0, 500.0), (3840 - 16 - 260, 16));
        assert_eq!(places.next(300.0, 400.0), (3840 - 16 - 300, 532));
        assert_eq!(places.next(200.0, 400.0), (3840 - 16 - 300 - 16 - 200, 16)); // the next column
    }

    #[test]
    fn a_timer_counts_and_stops() {
        let mut timer = Timer { length: Duration::from_secs(60), left: Duration::from_secs(60), ends: None, has_rung: false };
        timer.add(4);
        assert_eq!((timer.left(), timer.runs()), (Duration::from_secs(300), false));
        timer.start_or_stop();
        assert!(timer.runs() && !timer.is_done() && timer.left() <= Duration::from_secs(300));
        timer.start_or_stop();
        assert!(!timer.runs());
        timer.add(-20);
        assert_eq!(timer.left(), Duration::from_secs(60));
    }

    #[test]
    fn speeds_are_easy_to_read() {
        assert_eq!([820.0, 52_300.0, 1_440_000.0, 118_000_000.0].map(speed_words), [("1".into(), "KB/s"), ("52".into(), "KB/s"), ("1.4".into(), "MB/s"), ("118".into(), "MB/s")]);
    }
}
