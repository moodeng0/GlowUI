//! The notes GlowUI and its helper leave for each other, in memory they both can see.
//! Both programs use this same file, so they always agree.

#![allow(dead_code)] // each of the two uses its own part

use std::sync::atomic::{AtomicI32, AtomicI64, AtomicU16, AtomicU32, Ordering::SeqCst};

/// Windows starts the helper by this id: {6F01B535-876C-45FD-8A2D-739600C1E60E}
pub const HELPER_ID: u128 = 0x6F01B535_876C_45FD_8A2D_739600C1E60E;

/// And this one is for the top of a folder window, which is made another way: {A4C1F0D2-3B7E-4E58-9A35-6D0C8E51B7F4}
pub const TOP_BAR_ID: u128 = 0xA4C1F0D2_3B7E_4E58_9A35_6D0C8E51B7F4;

/// Explorer keeps an old helper until it restarts, so raise this after any change to the helper.
/// Each version has its own notes, so an old one just sleeps.
pub const VERSION: i32 = 3;

/// The full name of one of the shared things:
/// - "Notes": the memory itself
/// - "Asked" and "Answered": wake the other one up
/// - "Here": GlowUI holds on to it while it runs. When the helper can take it, GlowUI is gone.
pub fn name(process: u32, what: &str) -> String {
    let version = if what.starts_with(TASKS) { TASKS_VERSION } else { VERSION };
    let version = option_env!("GLOWUI_DEV").map_or(version.to_string(), String::from);
    format!("Local\\GlowUI.{version}.{process}.{what}")
}

/// Goes in front of the names above
pub const TASKBAR: &str = "";
pub const FOLDERS: &str = "Folders";
pub const TASKS: &str = "Tasks";

/// Task Manager has a version of its own. Windows runs it as administrator, so its helper sits where only an
/// administrator can change it. Raising this means that everyone has to say yes to Windows again, so only do that if
/// the notes for it change, or if its helper needs a fix.
pub const TASKS_VERSION: i32 = 1;

macro_rules! notes {
    ($name:ident: $($(#[$doc:meta])* $field:ident: $kind:ty,)*) => {
        #[repr(C)]
        pub struct $name { $($(#[$doc])* pub $field: $kind,)* }
    };
}

notes! {
    Notes:
    /// helper: which version is running
    version: AtomicI32,
    /// helper: how many taskbars or panels it drew on
    found: AtomicI32,
    /// helper: the last request it finished
    answered: AtomicI32,
    /// GlowUI: goes up with every request
    asked: AtomicI32,
    /// GlowUI: goes up when the helper should look for the taskbars again
    look_again: AtomicI32,
    /// GlowUI: 1 to write a log in the temp folder, for finding problems
    keep_log: AtomicI32,

    /// GlowUI: one of the styles below
    style: AtomicI32,
    /// GlowUI: how strong, red, green, blue
    color: AtomicU32,
    /// GlowUI: space around the bar. 0 fills the whole taskbar
    gap: AtomicI32,
    /// GlowUI: how round the corners are
    corner: AtomicI32,
    /// GlowUI: 1 for a thin light edge
    light: AtomicI32,
    /// GlowUI: 1 to put the apps and the clock on their own pieces of glass
    split: AtomicI32,
    /// GlowUI: the side of the screen the taskbar is on
    side: AtomicI32,
    /// GlowUI: one of the clocks below
    clock: AtomicI32,
    /// GlowUI: what the clock shows and what's hidden, added up from the list below
    corner_options: AtomicI32,
    /// GlowUI: the words on the clock, see `Face`
    face_font: AtomicI32,
    face_weight: AtomicI32,
    face_bigger: AtomicI32,
    face_ink: AtomicI32,
    face_color: AtomicU32,
    face_color2: AtomicU32,
    face_hours: AtomicI32,
    face_date: AtomicI32,

    /// GlowUI: one of the styles, for the pop-ups
    popup_style: AtomicI32,
    /// GlowUI: which pop-ups get it, added up from the list below
    popup_which: AtomicI32,
    /// GlowUI: how strong, red, green, blue
    popup_color: AtomicU32,
    /// GlowUI: how much they hide what's behind them, up to 100
    popup_cover: AtomicI32,
    /// GlowUI: how round their corners are
    popup_corner: AtomicI32,
    /// GlowUI: one of the edges below
    popup_edge: AtomicI32,
    /// GlowUI: how strong a glowing edge is, up to 100
    popup_glow: AtomicI32,

    /// GlowUI: the buttons and the slider in quick settings, see `Quick`
    quick_shape: AtomicI32,
    quick_off: AtomicI32,
    quick_slider: AtomicI32,
    quick_ink: AtomicI32,
    quick_color: AtomicU32,
    quick_color2: AtomicU32,

    /// GlowUI: the song on the taskbar, added up from the list below. 0 while nothing plays
    music: AtomicI32,
    /// GlowUI: how wide its words can get
    music_width: AtomicI32,
    /// GlowUI: the window that wants to know when you click one of its buttons
    music_window: AtomicI64,
    /// GlowUI: what moves while it plays, and where the song is. See `Tune`
    tune_motion: AtomicI32,
    tune_color: AtomicU32,
    tune_at: AtomicI32,
    tune_tick: AtomicI64,
    tune_length: AtomicI32,
    tune_line_tick: AtomicI64,
    tune_line_length: AtomicI32,
    /// GlowUI: goes up before and after writing the ones below, so it's odd in between
    song: AtomicI32,
    title: [AtomicU16; 128],
    artist: [AtomicU16; 128],
    /// Where the picture is
    cover: [AtomicU16; 320],
    /// What's being sung right now
    lyric: [AtomicU16; 160],
}

pub mod music {
    pub const ON: i32 = 1;
    /// Next to the clock, instead of on the other side
    pub const AT_END: i32 = 2;
    pub const COVER: i32 = 4;
    pub const ARTIST: i32 = 8;
    pub const BUTTONS: i32 = 16;
    pub const PLAYS: i32 = 32;
    /// Words that don't fit slide by
    pub const SLIDES: i32 = 64;
    /// What's being sung, instead of the artist
    pub const LYRICS: i32 = 128;
    /// A thin line that shows how far the song is
    pub const LINE: i32 = 256;
    /// Light around what's being sung
    pub const GLOW: i32 = 512;
    /// Not on your other screens
    pub const MAIN_ONLY: i32 = 1024;
}

/// What moves while a song plays
pub mod motion {
    pub const NONE: i32 = 0;
    /// Small bars that go up and down
    pub const BARS: i32 = 1;
    /// The cover turns like a record
    pub const RECORD: i32 = 2;
    /// Rings of light around the cover
    pub const PULSE: i32 = 3;
}

/// What the helper sends to that window after a click, with which button it was: 0 back, 1 pause, 2 next.
pub const MUSIC_CLICKED: u32 = 0x8000 + 40;

/// The words of a song.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub cover: String,
    pub lyric: String,
}

fn write_words(to: &[AtomicU16], words: &str) {
    let mut letters = words.encode_utf16();
    for (i, place) in to.iter().enumerate() {
        place.store(if i + 1 == to.len() { 0 } else { letters.next().unwrap_or(0) }, SeqCst);
    }
}

fn read_words(from: &[AtomicU16]) -> String {
    let letters: Vec<u16> = from.iter().map(|c| c.load(SeqCst)).take_while(|&c| c != 0).collect();
    String::from_utf16_lossy(&letters)
}

impl Song {
    pub fn write(&self, notes: &Notes) {
        notes.song.fetch_add(1, SeqCst);
        write_words(&notes.title, &self.title);
        write_words(&notes.artist, &self.artist);
        write_words(&notes.cover, &self.cover);
        write_words(&notes.lyric, &self.lyric);
        notes.song.fetch_add(1, SeqCst);
    }

    /// Nothing if it was changed while we were reading. Then there's another request on its way.
    pub fn read(notes: &Notes) -> Option<Self> {
        let before = notes.song.load(SeqCst);
        let song = Self {
            title: read_words(&notes.title),
            artist: read_words(&notes.artist),
            cover: read_words(&notes.cover),
            lyric: read_words(&notes.lyric),
        };
        (before % 2 == 0 && notes.song.load(SeqCst) == before).then_some(song)
    }
}

pub mod style {
    pub const NORMAL: i32 = 0;
    pub const CLEAR: i32 = 1;
    pub const BLUR: i32 = 2;
    pub const SOLID: i32 = 3;
}

pub mod side {
    pub const LEFT: i32 = 0;
    pub const TOP: i32 = 1;
    pub const RIGHT: i32 = 2;
    pub const BOTTOM: i32 = 3;
}

pub mod clock {
    pub const WINDOWS: i32 = 0;
    pub const BOLD: i32 = 1;
    pub const ONE_LINE: i32 = 2;
    pub const BIG: i32 = 3;
}

pub mod option {
    pub const SECONDS: i32 = 1;
    pub const NO_DATE: i32 = 2;
    pub const HIDE_ARROW: i32 = 8;
    pub const HIDE_LANGUAGE: i32 = 16;
    /// The date in the same colors as the time
    pub const DATE_TOO: i32 = 32;
}

/// The colors of the time
pub mod ink {
    pub const USUAL: i32 = 0;
    /// The ones in GlowUI's logo
    pub const GLOW: i32 = 1;
    pub const OWN: i32 = 2;
    /// From one color to the other
    pub const TWO: i32 = 3;
}

/// The fonts for clocks, with the names Windows has for them. All of these come with Windows.
pub const FONTS: [(&str, &str); 8] = [
    ("Windows", ""),
    ("Modern", "Bahnschrift"),
    ("Code", "Cascadia Mono"),
    ("Classic", "Georgia"),
    ("Poster", "Impact"),
    ("Pen", "Segoe Print"),
    ("Marker", "Ink Free"),
    ("Elegant", "Palatino Linotype"),
];

pub const WEIGHTS: [(&str, u16); 5] = [("Usual", 0), ("Thin", 300), ("Normal", 400), ("Bold", 700), ("Heavy", 900)];

/// How to write a date, in the way Windows understands. An empty one is all numbers.
pub const DATES: [&str; 6] = ["ddd d MMM", "dddd d MMMM", "dddd", "d MMM yyyy", "", "yyyy-MM-dd"];

/// The words on a clock. Everything is 0 for a normal one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Face {
    /// Which one from the list above
    pub font: i32,
    pub weight: i32,
    /// In percent, 0 is the normal size
    pub bigger: i32,
    pub ink: i32,
    pub color: u32,
    pub color2: u32,
    /// 12, 24, or 0 for what Windows is set to
    pub hours: i32,
    /// One of the dates above plus 1, or 0 for the clock's own
    pub date: i32,
}

impl Face {
    /// The name of the font, if it isn't the normal one.
    pub fn font(&self) -> Option<&'static str> {
        FONTS.get(self.font as usize).map(|(_, name)| *name).filter(|name| !name.is_empty())
    }

    pub fn weight(&self, usual: u16) -> u16 {
        WEIGHTS.get(self.weight as usize).map_or(usual, |&(_, weight)| if weight == 0 { usual } else { weight })
    }

    pub fn size(&self, usual: f64) -> f64 {
        usual * (100 + self.bigger.clamp(-50, 100)) as f64 / 100.0
    }

    /// How to write the time. Nothing if Windows should decide.
    pub fn time(&self, seconds: bool, marker: bool) -> Option<&'static str> {
        Some(match (self.hours, seconds, marker) {
            (12, false, false) => "h:mm",
            (12, false, true) => "h:mm tt",
            (12, true, false) => "h:mm:ss",
            (12, true, true) => "h:mm:ss tt",
            (24, false, _) => "HH:mm",
            (24, true, _) => "HH:mm:ss",
            _ => return None,
        })
    }

    pub fn date(&self) -> Option<&'static str> {
        DATES.get((self.date as usize).wrapping_sub(1)).copied()
    }
}

/// What moves on the taskbar while a song plays.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tune {
    /// One of the motions above
    pub motion: i32,
    /// The color of what moves
    pub color: u32,
    /// Where the song was, in milliseconds
    pub at: i32,
    /// When that was, in Windows' own count of milliseconds
    pub tick: i64,
    /// How long it is, or 0 if nobody knows
    pub length: i32,
    /// When they started to sing this line, and how long it takes. 0 if nobody knows
    pub line_tick: i64,
    pub line_length: i32,
}

pub mod which {
    pub const START: i32 = 1;
    pub const QUICK_SETTINGS: i32 = 2;
    /// And the calendar
    pub const NOTIFICATIONS: i32 = 4;
    pub const HIDDEN_ICONS: i32 = 8;
}

pub mod edge {
    pub const NONE: i32 = 0;
    pub const LINE: i32 = 1;
    /// A glow in the logo's colors
    pub const LOGO: i32 = 2;
    /// A glow in the pop-ups' own color
    pub const COLOR: i32 = 3;
    pub const RAINBOW: i32 = 4;
}

/// The shapes of the buttons in quick settings
pub mod tile {
    pub const WINDOWS: i32 = 0;
    pub const SQUARE: i32 = 1;
    pub const ROUND: i32 = 2;
    pub const PILL: i32 = 3;
}

/// What a button there looks like while it's off
pub mod off {
    pub const WINDOWS: i32 = 0;
    pub const GLASS: i32 = 1;
    pub const LINE: i32 = 2;
    /// Only the sign
    pub const BARE: i32 = 3;
}

/// The bar for the volume
pub mod slider {
    pub const WINDOWS: i32 = 0;
    pub const ROUND: i32 = 1;
    pub const THICK: i32 = 2;
}

/// The buttons and the slider in quick settings. Everything is 0 for the ones Windows has.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Quick {
    pub shape: i32,
    pub off: i32,
    pub slider: i32,
    /// One of the inks above
    pub ink: i32,
    pub color: u32,
    pub color2: u32,
}

/// One look, read out of the notes in one go.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub style: i32,
    pub color: u32,
    pub gap: i32,
    pub corner: i32,
    pub light: bool,
    pub split: bool,
    pub side: i32,
    pub clock: i32,
    pub options: i32,
    pub popup: Popup,
    pub quick: Quick,
    pub music: i32,
    pub music_width: i32,
    pub face: Face,
    pub tune: Tune,
    /// helper: a new number for every song. GlowUI doesn't fill this in.
    pub song: i32,
}

/// How the pop-ups look.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Popup {
    pub style: i32,
    pub which: i32,
    pub color: u32,
    pub cover: i32,
    pub corner: i32,
    pub edge: i32,
    pub glow: i32,
}

impl Look {
    pub fn read(notes: &Notes) -> Self {
        Self {
            style: notes.style.load(SeqCst),
            color: notes.color.load(SeqCst),
            gap: notes.gap.load(SeqCst),
            corner: notes.corner.load(SeqCst),
            light: notes.light.load(SeqCst) != 0,
            split: notes.split.load(SeqCst) != 0,
            side: notes.side.load(SeqCst),
            clock: notes.clock.load(SeqCst),
            options: notes.corner_options.load(SeqCst),
            popup: Popup {
                style: notes.popup_style.load(SeqCst),
                which: notes.popup_which.load(SeqCst),
                color: notes.popup_color.load(SeqCst),
                cover: notes.popup_cover.load(SeqCst),
                corner: notes.popup_corner.load(SeqCst),
                edge: notes.popup_edge.load(SeqCst),
                glow: notes.popup_glow.load(SeqCst),
            },
            quick: Quick {
                shape: notes.quick_shape.load(SeqCst),
                off: notes.quick_off.load(SeqCst),
                slider: notes.quick_slider.load(SeqCst),
                ink: notes.quick_ink.load(SeqCst),
                color: notes.quick_color.load(SeqCst),
                color2: notes.quick_color2.load(SeqCst),
            },
            music: notes.music.load(SeqCst),
            music_width: notes.music_width.load(SeqCst),
            face: Face {
                font: notes.face_font.load(SeqCst),
                weight: notes.face_weight.load(SeqCst),
                bigger: notes.face_bigger.load(SeqCst),
                ink: notes.face_ink.load(SeqCst),
                color: notes.face_color.load(SeqCst),
                color2: notes.face_color2.load(SeqCst),
                hours: notes.face_hours.load(SeqCst),
                date: notes.face_date.load(SeqCst),
            },
            tune: Tune {
                motion: notes.tune_motion.load(SeqCst),
                color: notes.tune_color.load(SeqCst),
                at: notes.tune_at.load(SeqCst),
                tick: notes.tune_tick.load(SeqCst),
                length: notes.tune_length.load(SeqCst),
                line_tick: notes.tune_line_tick.load(SeqCst),
                line_length: notes.tune_line_length.load(SeqCst),
            },
            song: notes.song.load(SeqCst),
        }
    }

    pub fn write(&self, notes: &Notes) {
        notes.style.store(self.style, SeqCst);
        notes.color.store(self.color, SeqCst);
        notes.gap.store(self.gap, SeqCst);
        notes.corner.store(self.corner, SeqCst);
        notes.light.store(self.light as i32, SeqCst);
        notes.split.store(self.split as i32, SeqCst);
        notes.side.store(self.side, SeqCst);
        notes.clock.store(self.clock, SeqCst);
        notes.corner_options.store(self.options, SeqCst);
        notes.popup_style.store(self.popup.style, SeqCst);
        notes.popup_which.store(self.popup.which, SeqCst);
        notes.popup_color.store(self.popup.color, SeqCst);
        notes.popup_cover.store(self.popup.cover, SeqCst);
        notes.popup_corner.store(self.popup.corner, SeqCst);
        notes.popup_edge.store(self.popup.edge, SeqCst);
        notes.popup_glow.store(self.popup.glow, SeqCst);
        notes.quick_shape.store(self.quick.shape, SeqCst);
        notes.quick_off.store(self.quick.off, SeqCst);
        notes.quick_slider.store(self.quick.slider, SeqCst);
        notes.quick_ink.store(self.quick.ink, SeqCst);
        notes.quick_color.store(self.quick.color, SeqCst);
        notes.quick_color2.store(self.quick.color2, SeqCst);
        notes.music.store(self.music, SeqCst);
        notes.music_width.store(self.music_width, SeqCst);
        notes.face_font.store(self.face.font, SeqCst);
        notes.face_weight.store(self.face.weight, SeqCst);
        notes.face_bigger.store(self.face.bigger, SeqCst);
        notes.face_ink.store(self.face.ink, SeqCst);
        notes.face_color.store(self.face.color, SeqCst);
        notes.face_color2.store(self.face.color2, SeqCst);
        notes.face_hours.store(self.face.hours, SeqCst);
        notes.face_date.store(self.face.date, SeqCst);
        notes.tune_motion.store(self.tune.motion, SeqCst);
        notes.tune_color.store(self.tune.color, SeqCst);
        notes.tune_at.store(self.tune.at, SeqCst);
        notes.tune_tick.store(self.tune.tick, SeqCst);
        notes.tune_length.store(self.tune.length, SeqCst);
        notes.tune_line_tick.store(self.tune.line_tick, SeqCst);
        notes.tune_line_length.store(self.tune.line_length, SeqCst);
    }

    /// True if there's nothing to draw at all.
    pub fn is_normal(&self) -> bool {
        let has_clock = self.clock != clock::WINDOWS || self.options != 0 || self.face != Face::default();
        self.style == style::NORMAL && !has_clock && self.popup.style == style::NORMAL && self.quick == Quick::default() && self.music == 0
    }
}

// ---- File Explorer's windows. They have notes of their own. ----

notes! {
    FolderNotes:
    /// helper: which version is running
    version: AtomicI32,
    /// helper: how many windows it's looking after
    found: AtomicI32,
    /// helper: the last request it finished
    answered: AtomicI32,
    /// GlowUI: goes up with every request
    asked: AtomicI32,
    /// GlowUI: 1 to write a log in the temp folder, for finding problems
    keep_log: AtomicI32,

    /// GlowUI: one of the kinds of glass below
    glass: AtomicI32,
    /// GlowUI: how strong, red, green, blue
    color: AtomicU32,
    /// GlowUI: which windows get it, added up from the list below
    windows: AtomicI32,
    /// GlowUI: extras, added up from the list below
    extras: AtomicI32,
    /// GlowUI: how far one step of the mouse wheel goes, 100 is normal
    scroll_reach: AtomicI32,
    /// GlowUI: how many milliseconds it takes to get there
    scroll_time: AtomicI32,
}

// These come from a program with fewer rights than Task Manager, so there's nothing in here but plain numbers.
notes! {
    TaskNotes:
    /// helper: which version is running
    version: AtomicI32,
    /// helper: how many windows have glass
    found: AtomicI32,
    /// helper: the last request it finished
    answered: AtomicI32,
    /// GlowUI: goes up with every request
    asked: AtomicI32,
    /// GlowUI: one of the kinds of glass below
    glass: AtomicI32,
    /// GlowUI: how strong, red, green, blue
    color: AtomicU32,
}

/// How Task Manager looks
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TaskLook {
    pub glass: i32,
    pub color: u32,
}

impl TaskLook {
    pub fn read(notes: &TaskNotes) -> Self {
        // It never does anything with a number it doesn't know.
        let glass = Some(notes.glass.load(SeqCst)).filter(|kind| (glass::NONE..=glass::SOLID).contains(kind)).unwrap_or(glass::NONE);
        Self { glass, color: notes.color.load(SeqCst) }
    }

    pub fn write(&self, notes: &TaskNotes) {
        notes.glass.store(self.glass, SeqCst);
        notes.color.store(self.color, SeqCst);
    }

    /// The same, the way the part for folder windows wants to hear it
    pub fn for_folders(self) -> FolderLook {
        FolderLook { glass: self.glass, color: self.color, windows: window::TASK_MANAGER, extras: extra::TOP_BAR, ..Default::default() }
    }
}

pub mod glass {
    pub const NONE: i32 = 0;
    pub const CLEAR: i32 = 1;
    pub const BLUR: i32 = 2;
    /// Blurs too, but keeps everything dark
    pub const DEEP: i32 = 3;
    /// Your wallpaper, very soft
    pub const MICA: i32 = 4;
    pub const SOLID: i32 = 5;
}

pub mod window {
    pub const FOLDERS: i32 = 1;
    pub const CONTROL_PANEL: i32 = 2;
    /// Properties, copying and so on
    pub const DIALOGS: i32 = 4;
    pub const TASK_MANAGER: i32 = 8;
}

pub mod extra {
    pub const FOLDER_SIZES: i32 = 1;
    pub const SMOOTH_SCROLLING: i32 = 2;
    /// See-through tabs, address bar and buttons too
    pub const TOP_BAR: i32 = 4;
    /// Round corners for the bars that show how full a disk is
    pub const ROUND_BARS: i32 = 8;
}

/// Everything about File Explorer's windows, read out of the notes in one go.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FolderLook {
    pub glass: i32,
    pub color: u32,
    pub windows: i32,
    pub extras: i32,
    pub scroll_reach: i32,
    pub scroll_time: i32,
}

impl FolderLook {
    pub fn read(notes: &FolderNotes) -> Self {
        Self {
            glass: notes.glass.load(SeqCst),
            color: notes.color.load(SeqCst),
            windows: notes.windows.load(SeqCst),
            extras: notes.extras.load(SeqCst),
            scroll_reach: notes.scroll_reach.load(SeqCst),
            scroll_time: notes.scroll_time.load(SeqCst),
        }
    }

    pub fn write(&self, notes: &FolderNotes) {
        notes.glass.store(self.glass, SeqCst);
        notes.color.store(self.color, SeqCst);
        notes.windows.store(self.windows, SeqCst);
        notes.extras.store(self.extras, SeqCst);
        notes.scroll_reach.store(self.scroll_reach, SeqCst);
        notes.scroll_time.store(self.scroll_time, SeqCst);
    }

    pub fn has_glass(&self) -> bool {
        self.glass != glass::NONE && self.windows != 0
    }

    pub fn has(&self, extra: i32) -> bool {
        self.extras & extra != 0
    }

    /// True if there's nothing to do at all.
    pub fn is_normal(&self) -> bool {
        !self.has_glass() && !self.has(extra::FOLDER_SIZES) && !self.has(extra::SMOOTH_SCROLLING) && !self.has(extra::ROUND_BARS)
    }
}
