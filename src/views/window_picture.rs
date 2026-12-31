//! Draws a folder window made of any glass, on your own wallpaper.

use super::{DEEP, SKY, main_view, song_picture, wallpaper::{Piece, Wallpaper}};
use crate::{
    extras::{
        music::{Motion, Music, Side, Spot, Track, tick},
        online::Verse,
    },
    folders::look::{Glass, WindowLook},
    taskbar::look::{Look, Shape, Style},
    ui::{Ui, paint::*},
};

/// A piece of desktop to put glass on
pub(super) struct Desktop<'a> {
    paint: &'a Painter,
    frame: Rect,
    piece: Option<Piece>,
}

impl<'a> Desktop<'a> {
    pub(super) fn new(paint: &'a Painter, wallpaper: &Wallpaper, frame: Rect) -> Self {
        let piece = wallpaper.fit(paint, frame);
        match &piece {
            Some(piece) => paint.picture(&piece.sharp, frame, 1.0),
            None => paint.fill(frame, 0.0, rgb(0x1B2A33)),
        }
        Self { paint, frame, piece }
    }

    fn soft(&self) {
        if let Some(piece) = &self.piece {
            self.paint.picture(&piece.soft, self.frame, 1.0);
        }
    }

    /// Fills the whole clip with a kind of glass.
    pub(super) fn glass(&self, glass: Glass, color: Color, strength: f32) {
        let (paint, all) = (self.paint, self.frame);
        match glass {
            Glass::Normal => paint.fill(all, 0.0, rgb(0x1B1B1D)),
            Glass::Clear => paint.fill(all, 0.0, color.with(strength)),
            Glass::Blur => {
                self.soft();
                paint.fill(all, 0.0, color.with(strength));
            }
            Glass::Deep => {
                self.soft();
                paint.fill(all, 0.0, rgb(0x0A1018).with(0.62));
                paint.fill(all, 0.0, color.with(strength * 0.6));
            }
            Glass::Mica => {
                self.soft();
                paint.fill(all, 0.0, rgb(0x1E2126).with(0.82));
            }
            Glass::Solid => paint.fill(all, 0.0, color),
        }
    }
}

/// A folder window. `scale` is 1 for a window that's 420 wide.
fn window(desktop: &Desktop, area: Rect, scale: f32, look: &WindowLook, sizes: bool) {
    let paint = desktop.paint;
    let at = |x: f32, y: f32, w: f32, h: f32| rect(area.x + x * scale, area.y + y * scale, w * scale, h * scale);
    let (wide, high) = (area.w / scale, area.h / scale);
    let line = |x: f32, y: f32, w: f32, strength: f32| paint.fill(at(x, y, w, 4.0), 2.0 * scale, white(strength));
    const TABS: f32 = 26.0;
    const TOP: f32 = 58.0;
    let round = 9.0 * scale;
    paint.shadow(area, round);
    paint.inside(area, round, 1.0, || {
        let glass = if look.folders { look.glass } else { Glass::Normal };
        desktop.glass(glass, look.color, look.strength() as f32);
        if glass == Glass::Normal || !look.top_bar {
            paint.fill(at(0.0, 0.0, wide, TABS), 0.0, rgb(0x232326));
            paint.fill(at(0.0, TABS, wide, TOP - TABS), 0.0, rgb(0x2D2D31));
            paint.fill(at(8.0, 5.0, 116.0, TABS), 5.0 * scale, rgb(0x2D2D31));
        } else {
            paint.fill(at(8.0, 5.0, 116.0, TABS - 5.0), 5.0 * scale, white(0.1));
        }

        // The tab and the three buttons
        folder(paint, at(15.0, 10.0, 13.0, 11.0), 1.0);
        line(34.0, 13.5, 50.0, 0.85);
        for (i, icon) in ["\u{E921}", "\u{E922}", "\u{E8BB}"].into_iter().enumerate() {
            paint.text(icon, at(wide - 66.0 + i as f32 * 21.0, 4.0, 18.0, 18.0), Font::icons(7.0 * scale), Align::Center, white(0.85));
        }
        // Back, forward, up, and the address
        for (i, icon) in ["\u{E72B}", "\u{E72A}", "\u{E74A}"].into_iter().enumerate() {
            paint.text(icon, at(8.0 + i as f32 * 20.0, TABS + 7.0, 18.0, 18.0), Font::icons(8.0 * scale), Align::Center, white(if i == 1 { 0.4 } else { 0.85 }));
        }
        let search = (wide * 0.24).min(96.0);
        paint.fill(at(72.0, TABS + 7.0, wide - 88.0 - search, 18.0), 4.0 * scale, white(0.09));
        line(82.0, TABS + 14.0, 34.0, 0.7);
        line(122.0, TABS + 14.0, 26.0, 0.7);
        paint.fill(at(wide - 8.0 - search, TABS + 7.0, search, 18.0), 4.0 * scale, white(0.09));
        paint.fill(at(0.0, TOP, wide, 1.0), 0.0, white(0.09));

        // Places on the left
        let side = (wide * 0.27).min(116.0);
        for (i, w) in [44.0, 58.0, 38.0, 52.0, 46.0, 34.0].into_iter().enumerate() {
            let y = TOP + 12.0 + i as f32 * 18.0;
            if i == 1 {
                paint.fill(at(6.0, y - 5.0, side - 12.0, 16.0), 4.0 * scale, white(0.1));
            }
            let spot = at(14.0, y - 2.0, 10.0, 9.0);
            paint.fill(spot, 2.5 * scale, Ink::corner_to_corner(spot, &[(0.0, SKY), (1.0, DEEP)]));
            line(30.0, y, (w * side / 116.0).min(side - 40.0), 0.6);
        }

        // Folders and files
        let from = side + 10.0;
        let room = wide - from - 12.0;
        for i in 0..((high - TOP) / 20.0) as usize {
            let y = TOP + 14.0 + i as f32 * 20.0;
            if i == 1 {
                paint.fill(at(from - 4.0, y - 6.0, room + 8.0, 18.0), 4.0 * scale, white(0.08));
            }
            let is_folder = i < 4;
            let spot = at(from + 2.0, y - 2.5, 13.0, 11.0);
            if is_folder {
                folder(paint, spot, 1.0);
            } else {
                paint.fill(at(from + 4.0, y - 3.5, 9.0, 12.0), 1.5 * scale, white(0.75));
            }
            line(from + 21.0, y, [70.0_f32, 52.0, 84.0, 60.0, 76.0, 48.0][i % 6].min(room * 0.36), 0.85);
            line(from + room * 0.52, y, (room * 0.2).min(48.0), 0.4);
            if !is_folder {
                line(from + room - 26.0, y, 26.0, 0.4);
            } else if sizes {
                let words = ["1.8 GB", "42.5 MB", "318 MB", "5.2 KB"][i];
                paint.text(words, at(from + room - 60.0, y - 6.0, 60.0, 16.0), Font::semibold(9.5 * scale), Align::Right, Ink::from(SKY));
            }
        }
    });
    paint.outline(area, round, 1.0, white(0.2));
}

fn folder(paint: &Painter, area: Rect, strength: f32) {
    let (light, dark) = (rgb(0xFFD867).with(strength), rgb(0xF2A62B).with(strength));
    paint.fill(rect(area.x, area.y, area.w * 0.46, area.h * 0.5), area.w * 0.1, dark);
    let front = rect(area.x, area.y + area.h * 0.17, area.w, area.h * 0.83);
    paint.fill(front, area.w * 0.12, Ink::down(front, &[(0.0, light), (1.0, dark)]));
}

fn frame_line(paint: &Painter, frame: Rect, round: f32) {
    paint.outline(frame, round, 1.0, white(0.14));
}

/// The big one, with a window in the middle.
pub fn large(ui: &Ui, wallpaper: &Wallpaper, frame: Rect, look: &WindowLook, sizes: bool) {
    let paint = ui.paint;
    paint.shadow(frame, 12.0);
    paint.inside(frame, 12.0, 1.0, || {
        let desktop = Desktop::new(paint, wallpaper, frame);
        let scale = (frame.h / 260.0).clamp(0.8, 1.3);
        let area = rect(frame.x + (frame.w - 480.0 * scale).max(48.0) / 2.0, frame.y + 26.0 * scale, frame.w - (frame.w - 480.0 * scale).max(48.0), frame.h - 48.0 * scale);
        window(&desktop, area, scale, look, sizes);
    });
    frame_line(paint, frame, 12.0);
}

/// For the cards: the top left part of a window, so there's more to see.
pub fn small(ui: &Ui, wallpaper: &Wallpaper, frame: Rect, look: &WindowLook) {
    let paint = ui.paint;
    paint.inside(frame, 6.0, ui.strength(), || {
        let desktop = Desktop::new(paint, wallpaper, frame);
        window(&desktop, rect(frame.x + 16.0, frame.y + 12.0, frame.w + 24.0, frame.h + 24.0), 0.62, look, false);
    });
    frame_line(paint, frame, 6.0);
}

/// For the themes: a little desktop with a window and the taskbar.
pub fn theme(ui: &Ui, wallpaper: &Wallpaper, frame: Rect, windows: &WindowLook, bar: &Look) {
    let paint = ui.paint;
    paint.inside(frame, 6.0, ui.strength(), || {
        let desktop = Desktop::new(paint, wallpaper, frame);
        let wide = frame.w * 0.62;
        window(&desktop, rect(frame.x + (frame.w - wide) / 2.0, frame.y + 9.0, wide, frame.h - 34.0), 0.42, windows, false);
        small_bar(&desktop, rect(frame.x, frame.bottom() - 17.0, frame.w, 17.0), bar);
    });
    frame_line(paint, frame, 6.0);
}

fn small_bar(desktop: &Desktop, area: Rect, look: &Look) {
    let paint = desktop.paint;
    let gap = if look.floats() { (look.gap as f32 * 0.4).max(1.5) } else { 0.0 };
    let round = if look.floats() { look.corner as f32 * 0.4 } else { 0.0 };
    let bar = area.inset(gap);
    let bar = rect(bar.x, bar.y, bar.w, bar.h);
    let middle = bar.x + bar.w / 2.0;
    let (glass, color, strength) = match look.style {
        Style::Normal => (Glass::Normal, look.color, 1.0),
        Style::Clear => (Glass::Clear, look.color, look.strength() as f32),
        Style::Blur => (Glass::Blur, look.color, look.strength() as f32),
        Style::Solid => (Glass::Solid, look.color, 1.0),
    };
    let piece = |part: Rect| {
        paint.inside(part, round, 1.0, || desktop.glass(glass, color, strength));
        if look.floats() {
            paint.outline(part, round, 0.8, white(0.25));
        }
    };
    if look.floats() && look.shape == Shape::Split {
        piece(rect(middle - 32.0, bar.y, 64.0, bar.h));
        piece(rect(bar.right() - 30.0, bar.y, 30.0, bar.h));
    } else {
        piece(bar);
    }
    for (i, color) in [0xF9B233, 0x35D07F, 0xF4577A, 0x9A6BFF, 0x3FC4FF].into_iter().enumerate() {
        let spot = rect(middle - 25.0 + i as f32 * 10.5, bar.middle() - 3.5, 7.0, 7.0);
        paint.fill(spot, 2.0, rgb(color));
    }
    paint.fill(rect(bar.right() - 21.0, bar.middle() - 3.0, 14.0, 2.0), 1.0, white(0.9));
    paint.fill(rect(bar.right() - 24.0, bar.middle() + 1.5, 17.0, 2.0), 1.0, white(0.55));
}

/// The taskbar with a song on it, and everything about it moves like the real one.
pub fn song_bar(ui: &mut Ui, wallpaper: &Wallpaper, frame: Rect, bar: &Look, music: &Music, track: &Option<Track>) {
    let paint = ui.paint;
    let is_moving = music.is_on && !ui.state.is_calm && track.as_ref().is_none_or(|t| t.is_playing);
    let has_motion = music.motion != Motion::None || music.slides || music.shows_lyrics;
    if is_moving && has_motion {
        ui.keep_moving();
    }
    let now = tick() as f64 / 1000.0;
    paint.shadow(frame, 12.0);
    paint.inside(frame, 12.0, 1.0, || {
        let desktop = Desktop::new(paint, wallpaper, frame);
        let gap = if bar.floats() { bar.gap as f32 } else { 0.0 };
        let area = rect(frame.x + gap, frame.bottom() - 48.0 - gap / 2.0, frame.w - 2.0 * gap, 48.0 - gap / 2.0);
        let round = if bar.floats() { bar.corner as f32 } else { 0.0 };
        let (glass, color, strength) = match bar.style {
            Style::Normal => (Glass::Normal, bar.color, 1.0),
            Style::Clear => (Glass::Clear, bar.color, bar.strength() as f32),
            Style::Blur => (Glass::Blur, bar.color, bar.strength() as f32),
            Style::Solid => (Glass::Solid, bar.color, 1.0),
        };
        paint.inside(area, round, 1.0, || desktop.glass(glass, color, strength));
        if bar.floats() {
            paint.outline(area, round, 1.0, white(0.22));
        }
        let middle = area.x + area.w / 2.0;
        for (i, color) in [0xF9B233, 0x35D07F, 0xF4577A, 0x9A6BFF, 0x3FC4FF].into_iter().enumerate() {
            let spot = rect(middle - 106.0 + i as f32 * 44.0, area.middle() - 13.0, 26.0, 26.0);
            paint.fill(spot, 7.0, rgb(color));
            paint.fill(spot, 7.0, Ink::down(spot, &[(0.0, white(0.16)), (1.0, black(0.18))]));
        }
        let clock = crate::system::time::now(false, true);
        paint.text(&clock, rect(area.right() - 84.0, area.middle() - 17.0, 72.0, 17.0), Font::new(12.0), Align::Right, white(1.0));
        paint.text(&crate::system::time::date(""), rect(area.right() - 104.0, area.middle() + 0.0, 92.0, 17.0), Font::new(12.0), Align::Right, white(1.0));
        if music.is_on {
            song(paint, area, middle - 120.0, music, track, now, is_moving);
        }
    });
    frame_line(paint, frame, 12.0);
}

/// `end` is where the icons in the middle start.
fn song(paint: &Painter, area: Rect, end: f32, music: &Music, track: &Option<Track>, now: f64, moves: bool) {
    const SPACE: f32 = 8.0;
    const COVER: f32 = 32.0;
    const BARS: f32 = 23.0;
    let sample = Track { title: "Your song".into(), artist: "Its artist".into(), is_playing: true, spot: Spot { at: 0, tick: 0, length: 0 }, ..Default::default() };
    let is_sample = track.is_none();
    let track = track.as_ref().unwrap_or(&sample);
    let color = if music.has_own_color { music.color } else { track.color.unwrap_or(SKY) };
    let has_bars = music.motion == Motion::Bars;
    let around = if music.shows_cover { COVER + SPACE } else { 0.0 } + if has_bars { BARS + SPACE } else { 0.0 } + if music.shows_buttons { 84.0 + SPACE } else { 0.0 };

    // The line below the name: what they sing, or who
    let sample_line = Verse { at: 0, length: 2600, text: "And the words light up while you listen".into() };
    let verse = if is_sample { Some(&sample_line) } else { track.sung() };
    let sung = music.shows_lyrics && (is_sample || track.lyrics.is_some());
    let below = if sung { verse.map(|v| v.text.as_str()).filter(|t| !t.is_empty()).unwrap_or("\u{266A}") } else { track.artist.as_str() };
    let part = match verse {
        Some(_) if is_sample => ((now % 4.2) / 2.8).min(1.0) as f32,
        Some(verse) => ((track.now() - verse.at) as f32 / verse.length.max(1) as f32).clamp(0.0, 1.0),
        None => 1.0,
    };
    let (top_font, low_font) = (Font::semibold(12.0), if sung { Font::semibold(12.0) } else { Font::new(11.0) });
    let has_low = music.shows_artist || sung;
    let width = |words: &str, font: Font| paint.measure(words, font).0 + 1.0;
    let wanted = width(&track.title, top_font).max(if has_low { width(below, low_font) } else { 0.0 });
    let room = if music.side == Side::Start { end - area.x - 12.0 - around } else { 1000.0 };
    let words = wanted.min(music.width as f32).min(room.max(40.0));
    let mut x = if music.side == Side::Start { area.x + 12.0 } else { area.right() - 110.0 - around - words };

    if music.shows_cover {
        let place = rect(x, area.middle() - COVER / 2.0, COVER, COVER);
        if music.motion == Motion::Pulse && moves {
            song_picture::pulse(paint, place, 5.0, color, now);
        }
        let picture = main_view::cover(paint, &Some(track.clone()));
        song_picture::moving_cover(paint, place, 5.0, picture.as_ref(), music.motion == Motion::Record, if moves { now } else { 0.0 });
        x += COVER + SPACE;
    }
    // Words that don't fit wait a moment at both ends, and slide in between.
    let slide = |text: &str, font: Font| {
        const WAIT: f64 = 2.0;
        const SPEED: f64 = 34.0;
        let too_long = (width(text, font) - words) as f64;
        if !music.slides || too_long < 1.0 || !moves {
            return 0.0;
        }
        let one = too_long / SPEED;
        let at = now % (2.0 * (WAIT + one));
        let far = if at < WAIT { 0.0 } else if at < WAIT + one { at - WAIT } else if at < 2.0 * WAIT + one { one } else { 2.0 * (WAIT + one) - at };
        -(far * SPEED) as f32
    };
    let line = music.shows_line as u8 as f32 * 5.0;
    let high = if has_low { 32.0 } else { 16.0 } + line;
    let top = area.middle() - high / 2.0;
    let say = |text: &str, y: f32, font: Font, strength: f32| {
        let place = rect(x, y, words, 16.0);
        let moved = slide(text, font);
        let place = if music.slides { rect(place.x + moved, place.y, width(text, font) + 2.0, place.h) } else { place };
        paint.text(text, place, font, Align::Left, white(strength));
    };
    paint.inside(rect(x, area.y, words, area.h), 0.0, 1.0, || {
        say(&track.title, top, top_font, 1.0);
        if !sung && music.shows_artist {
            say(below, top + 16.0, low_font, 0.75);
        }
    });
    if sung {
        let wide = width(below, low_font);
        // It stays with the word they're at.
        let far = (wide - words).max(0.0) * if music.slides { ((part - 0.3) / 0.45).clamp(0.0, 1.0) } else { 0.0 };
        let place = rect(x - far, top + 16.0, wide + 1.0, 16.0);
        paint.inside(rect(x - 14.0, area.y, words + 28.0, area.h), 0.0, 1.0, || {
            if music.lyrics_glow {
                paint.light_around(below, place, low_font, Align::Left, color.with(0.9), 6.0);
            }
        });
        paint.inside(rect(x, area.y, words, area.h), 0.0, 1.0, || song_picture::sung_words(paint, below, place, low_font, part, color, 1.0));
    }
    if music.shows_line {
        let place = rect(x, top + high - 3.0, words, 2.0);
        let part = if track.spot.length > 0 { track.now() as f32 / track.spot.length as f32 } else { 0.4 };
        paint.fill(place, 1.0, white(0.22));
        paint.fill(rect(place.x, place.y, place.w * part.clamp(0.0, 1.0), place.h), 1.0, color);
    }
    x += words + SPACE;
    if has_bars {
        song_picture::bars(paint, rect(x, area.middle() - 8.0, BARS, 16.0), color, track.is_playing.then_some(if moves { now } else { 0.4 }));
        x += BARS + SPACE;
    }
    if music.shows_buttons {
        for (i, icon) in ["\u{E892}", if track.is_playing { "\u{E769}" } else { "\u{E768}" }, "\u{E893}"].into_iter().enumerate() {
            paint.text(icon, rect(x + i as f32 * 28.0, area.middle() - 14.0, 28.0, 28.0), Font::icons(if i == 1 { 14.0 } else { 12.0 }), Align::Center, white(0.95));
        }
    }
}

/// The cover of a song, or something nice if it has none.
pub fn cover(paint: &Painter, area: Rect, round: f32, picture: Option<&Picture>) {
    match picture {
        Some(picture) => paint.inside(area, round, 1.0, || paint.picture(picture, area, 1.0)),
        None => {
            paint.fill(area, round, Ink::corner_to_corner(area, &[(0.0, SKY), (0.55, DEEP), (1.0, rgb(0x9A3BFF))]));
            paint.text("\u{EC4F}", area, Font::icons(area.w * 0.42), Align::Center, white(0.95));
        }
    }
}
