//! How the taskbar should look.

use super::notes::{self, clock, edge, option, which};
use crate::{
    extras::music::{Motion, Music, Side, Track, WIDTH},
    ui::paint::{Color, rgb},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Style {
    /// The way Windows draws it
    #[serde(rename = "Windows")]
    Normal,
    Clear,
    Blur,
    Solid,
}

impl Style {
    pub const ALL: [(Style, &str); 4] = [(Style::Normal, "Normal"), (Style::Clear, "Clear"), (Style::Blur, "Blur"), (Style::Solid, "Solid")];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Full,
    /// One bar with space around it and round corners
    Floating,
    /// The apps and the clock on their own pieces of glass
    Split,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ClockStyle {
    #[default]
    Windows,
    Bold,
    OneLine,
    Big,
}

impl ClockStyle {
    pub const ALL: [(ClockStyle, &str); 4] =
        [(ClockStyle::Windows, "Windows"), (ClockStyle::Bold, "Bold"), (ClockStyle::OneLine, "One line"), (ClockStyle::Big, "Big")];
}

/// The background of the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub style: Style,
    pub color: Color,
    /// How much of the color to mix in, from 0 to 1. Solid always uses all of it.
    pub tint: f64,
    pub shape: Shape,
    /// The space around a floating bar
    pub gap: f64,
    /// How round a floating bar is
    pub corner: f64,
}

pub const GAP: (f64, f64) = (2.0, 8.0);
pub const CORNER: (f64, f64) = (0.0, 20.0);

pub fn to_byte(value: f64) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

impl Look {
    pub const NORMAL: Look = Look { style: Style::Normal, color: rgb(0x2FA8FF), tint: 0.3, shape: Shape::Full, gap: 6.0, corner: 14.0 };

    pub fn floats(&self) -> bool {
        self.style != Style::Normal && self.shape != Shape::Full
    }

    /// How much of the color you see, with the style taken into account.
    pub fn strength(&self) -> f64 {
        if self.style == Style::Solid { 1.0 } else { self.tint }
    }

    /// True if both give the same taskbar. Settings that don't matter for the style are ignored.
    pub fn looks_like(&self, other: &Look) -> bool {
        if self.style != other.style {
            return false;
        }
        if self.style == Style::Normal {
            return true;
        }
        let (mine, its) = (to_byte(self.strength()), to_byte(other.strength()));
        let same_color = mine == its && (mine == 0 || self.color == other.color);
        let same_size = self.gap.round() == other.gap.round() && self.corner.round() == other.corner.round();
        same_color && self.shape == other.shape && (self.shape == Shape::Full || same_size)
    }
}

/// The color of the time on a clock
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimeColor {
    /// White, or black if Windows is light
    #[default]
    Usual,
    /// The logo's colors
    Glow,
    Own,
    /// From one color to the other
    Two,
}

impl TimeColor {
    pub const ALL: [(TimeColor, &str); 4] =
        [(TimeColor::Usual, "Usual"), (TimeColor::Glow, "GlowUI"), (TimeColor::Own, "One color"), (TimeColor::Two, "Two colors")];
}

/// The words on a clock. The taskbar and the widget each have their own.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Face {
    /// Which one from the lists in notes.rs. 0 is the normal one for all of these.
    pub font: usize,
    pub weight: usize,
    pub date: usize,
    /// 12, 24, or 0 for what Windows is set to
    pub hours: u8,
    /// 1 is normal
    pub size: f64,
    pub colors: TimeColor,
    #[serde(with = "as_hex")]
    pub color: Color,
    #[serde(with = "as_hex")]
    pub color2: Color,
    /// The date in the same colors
    pub colors_date: bool,
}

pub const FACE_SIZE: (f64, f64) = (0.8, 1.5);

impl Face {
    pub const NORMAL: Face = Face {
        font: 0,
        weight: 0,
        date: 0,
        hours: 0,
        size: 1.0,
        colors: TimeColor::Usual,
        color: rgb(0x5CF0FF),
        color2: rgb(0xFF4FD8),
        colors_date: false,
    };

    /// The way the helper knows it. The pictures use this too, so they're always the same.
    pub fn note(&self) -> notes::Face {
        let plain = |color: Color| note_color(color, 0.0);
        let (color, color2) = match self.colors {
            TimeColor::Usual | TimeColor::Glow => (0, 0),
            TimeColor::Own => (plain(self.color), 0),
            TimeColor::Two => (plain(self.color), plain(self.color2)),
        };
        notes::Face {
            font: self.font.min(notes::FONTS.len() - 1) as i32,
            weight: self.weight.min(notes::WEIGHTS.len() - 1) as i32,
            bigger: (self.size.clamp(FACE_SIZE.0, FACE_SIZE.1) * 100.0).round() as i32 - 100,
            ink: match self.colors {
                TimeColor::Usual => notes::ink::USUAL,
                TimeColor::Glow => notes::ink::GLOW,
                TimeColor::Own => notes::ink::OWN,
                TimeColor::Two => notes::ink::TWO,
            },
            color,
            color2,
            hours: if matches!(self.hours, 12 | 24) { self.hours as i32 } else { 0 },
            date: if self.date > notes::DATES.len() { 0 } else { self.date as i32 },
        }
    }

    /// Settings you can't see right now don't count.
    pub fn looks_like(&self, other: &Self) -> bool {
        let shows_color_on_date = |f: &Self| f.colors_date && f.colors != TimeColor::Usual;
        self.note() == other.note() && shows_color_on_date(self) == shows_color_on_date(other)
    }
}

impl Default for Face {
    fn default() -> Self {
        Self::NORMAL
    }
}

/// The clock, and everything around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub clock: ClockStyle,
    pub shows_seconds: bool,
    pub shows_date: bool,
    pub face: Face,
    pub hides_arrow: bool,
    pub hides_language: bool,
    pub popups: Popups,
    pub quick: Quick,
}

/// The shape of the buttons in quick settings
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TileShape {
    #[default]
    Windows,
    Square,
    Round,
    Pill,
}

/// What the buttons look like that are off
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TileOff {
    #[default]
    Windows,
    Glass,
    Line,
    Bare,
}

/// The bar for the volume and the brightness
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Slider {
    #[default]
    Windows,
    Round,
    Thick,
}

impl TileShape {
    pub const ALL: [(TileShape, &str); 4] = [(TileShape::Windows, "Usual"), (TileShape::Square, "Square"), (TileShape::Round, "Round"), (TileShape::Pill, "Pill")];
}
impl TileOff {
    pub const ALL: [(TileOff, &str); 4] = [(TileOff::Windows, "Usual"), (TileOff::Glass, "Glass"), (TileOff::Line, "Outline"), (TileOff::Bare, "Nothing")];
}
impl Slider {
    pub const ALL: [(Slider, &str); 3] = [(Slider::Windows, "Usual"), (Slider::Round, "Thicker"), (Slider::Thick, "Thickest")];
}

/// The buttons and the slider in quick settings
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Quick {
    pub shape: TileShape,
    pub off: TileOff,
    pub slider: Slider,
    pub colors: TimeColor,
    #[serde(with = "as_hex")]
    pub color: Color,
    #[serde(with = "as_hex")]
    pub color2: Color,
}

impl Quick {
    pub const NORMAL: Quick =
        Quick { shape: TileShape::Windows, off: TileOff::Windows, slider: Slider::Windows, colors: TimeColor::Usual, color: rgb(0x5CF0FF), color2: rgb(0x8A5CFF) };

    /// The way the helper knows it. The pictures use this too.
    pub fn note(&self) -> notes::Quick {
        let plain = |color: Color| note_color(color, 0.0);
        let (ink, color, color2) = match self.colors {
            TimeColor::Usual => (notes::ink::USUAL, 0, 0),
            TimeColor::Glow => (notes::ink::GLOW, 0, 0),
            TimeColor::Own => (notes::ink::OWN, plain(self.color), 0),
            TimeColor::Two => (notes::ink::TWO, plain(self.color), plain(self.color2)),
        };
        notes::Quick {
            shape: match self.shape {
                TileShape::Windows => notes::tile::WINDOWS,
                TileShape::Square => notes::tile::SQUARE,
                TileShape::Round => notes::tile::ROUND,
                TileShape::Pill => notes::tile::PILL,
            },
            off: match self.off {
                TileOff::Windows => notes::off::WINDOWS,
                TileOff::Glass => notes::off::GLASS,
                TileOff::Line => notes::off::LINE,
                TileOff::Bare => notes::off::BARE,
            },
            slider: match self.slider {
                Slider::Windows => notes::slider::WINDOWS,
                Slider::Round => notes::slider::ROUND,
                Slider::Thick => notes::slider::THICK,
            },
            ink,
            color,
            color2,
        }
    }

    pub fn is_on(&self) -> bool {
        self.note() != notes::Quick::default()
    }

    /// Colors you can't see right now don't count.
    pub fn looks_like(&self, other: &Self) -> bool {
        self.note() == other.note()
    }
}

impl Default for Quick {
    fn default() -> Self {
        Self::NORMAL
    }
}

/// Finished looks for quick settings. To add one, copy a line and change it.
pub const QUICK_THEMES: [(&str, Quick); 8] = [
    ("Windows", Quick::NORMAL),
    ("Glow", quick(TileShape::Round, TileOff::Glass, Slider::Round, 0x5CF0FF, 0x4B5BFF)),
    ("Bubble", quick(TileShape::Pill, TileOff::Glass, Slider::Thick, 0x7BE0FF, 0xB58CFF)),
    ("Candy", quick(TileShape::Pill, TileOff::Glass, Slider::Thick, 0xFF7AB8, 0xFFB36B)),
    ("Mint", quick(TileShape::Round, TileOff::Line, Slider::Round, 0x6BF7B8, 0x1FB6D4)),
    ("Ember", quick(TileShape::Square, TileOff::Glass, Slider::Thick, 0xFFC83D, 0xFF4D4D)),
    ("Neon", quick(TileShape::Pill, TileOff::Line, Slider::Round, 0xF25CFF, 0x5B7CFF)),
    ("Mono", quick(TileShape::Round, TileOff::Bare, Slider::Thick, 0xFFFFFF, 0xC9D3E6)),
];

const fn quick(shape: TileShape, off: TileOff, slider: Slider, color: u32, color2: u32) -> Quick {
    Quick { shape, off, slider, colors: TimeColor::Two, color: rgb(color), color2: rgb(color2) }
}

/// Everything that pops up from the taskbar: Start, quick settings, notifications, the calendar and the hidden icons.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Popups {
    pub style: Style,
    // Which ones
    pub start: bool,
    pub quick_settings: bool,
    pub notifications: bool,
    pub hidden_icons: bool,

    pub edge: PopupEdge,
    /// How strong a glowing edge is, from 0 to 1
    pub glow: f64,
    /// How round the corners are
    pub corner: f64,
    /// False for the same color as the taskbar
    pub has_own_color: bool,
    #[serde(with = "as_hex")]
    pub color: Color,
    /// How much of the color to mix in, from 0 to 1
    pub tint: f64,
    pub see_through: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PopupEdge {
    None,
    Line,
    /// Glows in the logo's colors
    #[serde(alias = "Glowbar")]
    Logo,
    /// Glows in the color of the pop-ups
    Color,
    Rainbow,
}

impl PopupEdge {
    pub const ALL: [(PopupEdge, &str); 5] = [
        (PopupEdge::None, "None"),
        (PopupEdge::Line, "Line"),
        (PopupEdge::Logo, "GlowUI"),
        (PopupEdge::Color, "Color"),
        (PopupEdge::Rainbow, "Rainbow"),
    ];

    pub fn glows(self) -> bool {
        !matches!(self, PopupEdge::None | PopupEdge::Line)
    }
}

pub const POPUP_CORNER: (f64, f64) = (0.0, 24.0);

impl Popups {
    pub const NORMAL: Popups = Popups {
        style: Style::Normal,
        start: true,
        quick_settings: true,
        notifications: true,
        hidden_icons: true,
        edge: PopupEdge::Logo,
        glow: 0.5,
        corner: 8.0, // like Windows
        has_own_color: false,
        color: rgb(0x2FA8FF),
        tint: 0.2,
        see_through: 0.6,
    };

    pub fn is_on(&self) -> bool {
        self.style != Style::Normal && (self.start || self.quick_settings || self.notifications || self.hidden_icons)
    }

    /// The file with your settings can have anything in it.
    pub fn within_limits(self) -> Self {
        let part = |value: f64| value.clamp(0.0, 1.0);
        Self {
            glow: part(self.glow),
            corner: self.corner.clamp(POPUP_CORNER.0, POPUP_CORNER.1),
            tint: part(self.tint),
            see_through: part(self.see_through),
            ..self
        }
    }
}

impl Default for Popups {
    fn default() -> Self {
        Self::NORMAL
    }
}

/// Saves a color as #RRGGBB.
pub mod as_hex {
    use super::{Color, read_hex, to_hex};
    use crate::ui::paint::rgb;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(color: &Color, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&to_hex(*color))
    }

    pub fn deserialize<'a, D: Deserializer<'a>>(from: D) -> Result<Color, D::Error> {
        Ok(read_hex(&String::deserialize(from)?).unwrap_or(rgb(0x2FA8FF)))
    }
}

impl Corner {
    pub const NORMAL: Corner = Corner {
        clock: ClockStyle::Windows,
        shows_seconds: false,
        shows_date: true,
        face: Face::NORMAL,
        hides_arrow: false,
        hides_language: false,
        popups: Popups::NORMAL,
        quick: Quick::NORMAL,
    };
}

/// A finished look you can pick with one click. To add one, copy a line and change it.
pub const READY: [(&str, Look); 6] = [
    ("Crystal", ready(Style::Clear, 0xFFFFFF, 0.0, Shape::Full, 6.0, 14.0)),
    ("Frost", ready(Style::Blur, 0xFFFFFF, 0.14, Shape::Floating, 6.0, 14.0)),
    ("Smoke", ready(Style::Blur, 0x000000, 0.55, Shape::Split, 6.0, 14.0)),
    ("Ocean", ready(Style::Blur, 0x0060FF, 0.4, Shape::Split, 8.0, 20.0)),
    ("Sunset", ready(Style::Blur, 0xFF4A1F, 0.4, Shape::Floating, 8.0, 20.0)),
    ("Mint", ready(Style::Clear, 0x1FD49A, 0.35, Shape::Split, 4.0, 10.0)),
];

const fn ready(style: Style, color: u32, tint: f64, shape: Shape, gap: f64, corner: f64) -> Look {
    Look { style, color: rgb(color), tint, shape, gap, corner }
}

/// Everything the helper in Explorer needs to know, in the way it wants to hear it.
pub fn for_helper(look: &Look, corner: &Corner, music: &Music, song: Option<&Track>, side: i32) -> notes::Look {
    let floats = look.floats();
    let mut options = 0;
    for (is_on, bit) in [
        (corner.shows_seconds, option::SECONDS),
        (!corner.shows_date, option::NO_DATE),
        (corner.face.colors_date && corner.face.colors != TimeColor::Usual, option::DATE_TOO),
        (corner.hides_arrow, option::HIDE_ARROW),
        (corner.hides_language, option::HIDE_LANGUAGE),
    ] {
        options |= if is_on { bit } else { 0 };
    }
    let mut parts = 0;
    let mut tune = notes::Tune::default();
    if let (true, Some(song)) = (music.is_on, song) {
        parts = notes::music::ON;
        let (sings, has_line) = (music.shows_lyrics && song.lyrics.is_some(), music.shows_line && song.spot.length > 0);
        for (is_on, bit) in [
            (sings, notes::music::LYRICS),
            (sings && music.lyrics_glow, notes::music::GLOW),
            (music.slides, notes::music::SLIDES),
            (has_line, notes::music::LINE),
            (music.only_main_screen, notes::music::MAIN_ONLY),
            (music.side == Side::End, notes::music::AT_END),
            (music.shows_cover, notes::music::COVER),
            (music.shows_artist && !song.artist.is_empty(), notes::music::ARTIST),
            (music.shows_buttons, notes::music::BUTTONS),
            (song.is_playing, notes::music::PLAYS),
        ] {
            parts |= if is_on { bit } else { 0 };
        }
        let color = if music.has_own_color { music.color } else { song.color.unwrap_or(music.color) };
        tune = notes::Tune {
            motion: match music.motion {
                Motion::None => notes::motion::NONE,
                Motion::Bars => notes::motion::BARS,
                Motion::Record => notes::motion::RECORD,
                Motion::Pulse => notes::motion::PULSE,
            },
            color: note_color(color, 0.0),
            ..Default::default()
        };
        if has_line {
            (tune.at, tune.tick, tune.length) = (song.spot.at, song.spot.tick, song.spot.length);
        }
        if let Some(verse) = song.sung().filter(|_| sings) {
            (tune.line_tick, tune.line_length) = (song.spot.tick - song.spot.at as i64 + verse.at as i64, verse.length);
        }
    }
    notes::Look {
        style: note_style(look.style),
        color: note_color(look.color, look.strength()),
        gap: if floats { look.gap.round() as i32 } else { 0 },
        corner: if floats { look.corner.round() as i32 } else { 0 },
        light: floats,
        split: floats && look.shape == Shape::Split,
        side,
        clock: match corner.clock {
            ClockStyle::Windows => clock::WINDOWS,
            ClockStyle::Bold => clock::BOLD,
            ClockStyle::OneLine => clock::ONE_LINE,
            ClockStyle::Big => clock::BIG,
        },
        options,
        face: corner.face.note(),
        tune,
        popup: if corner.popups.hidden_icons { for_popups(&corner.popups, look) } else { Default::default() },
        quick: Default::default(), // that's in another program
        music: parts,
        music_width: music.width.clamp(WIDTH.0, WIDTH.1).round() as i32,
        song: 0,
    }
}

/// The same for the helpers in the programs behind the pop-ups.
pub fn for_popups(popups: &Popups, look: &Look) -> notes::Popup {
    if !popups.is_on() {
        return Default::default();
    }
    let which = [
        (popups.start, which::START),
        (popups.quick_settings, which::QUICK_SETTINGS),
        (popups.notifications, which::NOTIFICATIONS),
        (popups.hidden_icons, which::HIDDEN_ICONS),
    ];
    notes::Popup {
        style: note_style(popups.style),
        which: which.into_iter().filter(|(is_on, _)| *is_on).map(|(_, bit)| bit).sum(),
        color: note_color(if popups.has_own_color { popups.color } else { look.color }, popups.tint),
        // Never nothing, or you couldn't read what's on them.
        cover: ((1.0 - popups.see_through * 0.85) * 100.0).round() as i32,
        corner: popups.corner.round() as i32,
        edge: match popups.edge {
            PopupEdge::None => edge::NONE,
            PopupEdge::Line => edge::LINE,
            PopupEdge::Logo => edge::LOGO,
            PopupEdge::Color => edge::COLOR,
            PopupEdge::Rainbow => edge::RAINBOW,
        },
        glow: (popups.glow * 100.0).round() as i32,
    }
}

fn note_style(style: Style) -> i32 {
    match style {
        Style::Normal => notes::style::NORMAL,
        Style::Clear => notes::style::CLEAR,
        Style::Blur => notes::style::BLUR,
        Style::Solid => notes::style::SOLID,
    }
}

fn note_color(color: Color, strength: f64) -> u32 {
    (to_byte(strength) as u32) << 24 | (color.r as u32) << 16 | (color.g as u32) << 8 | color.b as u32
}

/// Hue is 0 to 360. Strength and brightness are 0 to 1.
pub fn from_hsv(hue: f64, strength: f64, brightness: f64) -> Color {
    let channel = |offset: f64| {
        let k = (offset + hue.rem_euclid(360.0) / 60.0) % 6.0;
        to_byte(brightness - brightness * strength * k.min(4.0 - k).clamp(0.0, 1.0))
    };
    Color { r: channel(5.0), g: channel(3.0), b: channel(1.0), a: 1.0 }
}

pub fn to_hsv(c: Color) -> (f64, f64, f64) {
    let (r, g, b) = (c.r as f64, c.g as f64, c.b as f64);
    let most = r.max(g).max(b);
    let range = most - r.min(g).min(b);
    let hue = if range == 0.0 {
        0.0
    } else if most == r {
        (g - b) / range
    } else if most == g {
        (b - r) / range + 2.0
    } else {
        (r - g) / range + 4.0
    };
    ((hue * 60.0).rem_euclid(360.0), if most == 0.0 { 0.0 } else { range / most }, most / 255.0)
}

pub fn read_hex(text: &str) -> Option<Color> {
    let text = text.trim().trim_start_matches('#');
    if text.len() == 6 && text.is_ascii() { u32::from_str_radix(text, 16).ok().map(rgb) } else { None }
}

pub fn to_hex(c: Color) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_survive_the_round_trip() {
        for value in [0xFF0000, 0x00FF3C, 0x1FD49A, 0x0060FF, 0x123456, 0xFFFFFF, 0x000000, 0x808080] {
            let (h, s, v) = to_hsv(rgb(value));
            assert_eq!(from_hsv(h, s, v), rgb(value), "{value:06X}");
            assert_eq!(read_hex(&to_hex(rgb(value))), Some(rgb(value)));
        }
        assert_eq!(read_hex("#12345"), None);
        assert_eq!(read_hex("12345é"), None);
    }

    #[test]
    fn looks_ignore_what_you_cannot_see() {
        let clear = Look { style: Style::Clear, tint: 0.0, ..Look::NORMAL };
        assert!(clear.looks_like(&Look { color: rgb(0x123456), gap: 3.0, ..clear }));
        assert!(!clear.looks_like(&Look { shape: Shape::Split, ..clear }));
        assert!(Look::NORMAL.looks_like(&Look { tint: 0.9, ..Look::NORMAL }));
        for (i, (_, a)) in READY.iter().enumerate() {
            for (j, (_, b)) in READY.iter().enumerate() {
                assert_eq!(a.looks_like(b), i == j);
            }
        }
    }
}
