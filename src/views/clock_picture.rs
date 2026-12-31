//! Draws the clocks you can pick, the same way the helper puts them on the real taskbar.

use crate::{
    system::time,
    taskbar::{
        look::{ClockStyle, Corner, Face, TimeColor},
        notes,
    },
    ui::paint::*,
};

const SEMIBOLD: i32 = 600;
const BOLD: i32 = 700;
/// The gradient from the logo, a little brighter at the end so it's easy to read
const GLOW: [(f32, Color); 3] = [(0.0, rgb(0x5CF0FF)), (0.5, rgb(0x2FA8FF)), (1.0, rgb(0x6F7BFF))];

/// The colors of the time on a clock. `usual` is for one without colors of its own.
pub fn time_ink(face: &Face, area: Rect, opacity: f32, usual: Color) -> Ink {
    let across = |stops: Vec<(f32, Color)>| {
        let stops = stops.into_iter().map(|(at, color)| (at, color.with(opacity))).collect();
        Ink::Line { stops, from: (area.x, area.y), to: (area.right(), area.y + area.h * 0.35) }
    };
    match face.colors {
        TimeColor::Usual => usual.with(usual.a * opacity).into(),
        TimeColor::Glow => across(GLOW.to_vec()),
        TimeColor::Own => face.color.with(opacity).into(),
        TimeColor::Two => across(vec![(0.0, face.color), (1.0, face.color2)]),
    }
}

/// One of the fonts for clocks, in the size and weight you picked.
pub fn face_font(note: &notes::Face, size: f32, weight: i32) -> Font {
    Font { size: note.size(size as f64) as f32, weight, letters: if note.font == 0 { Letters::Text } else { Letters::Clock(note.font as u8) } }
}

struct Words {
    text: String,
    area: Rect,
    font: Font,
    is_time: bool,
}

/// Every word on a clock, and where it is.
pub struct Clock {
    pub width: f32,
    pub height: f32,
    words: Vec<Words>,
    face: Face,
    /// Windows' own clock has both lines in the same white.
    is_plain: bool,
}

#[derive(Clone, Copy)]
enum Side {
    Middle,
    Right,
}

impl Clock {
    pub fn new(paint: &Painter, corner: &Corner, is_upright: bool) -> Self {
        let mut clock = Self { width: 0.0, height: 0.0, words: Vec::new(), face: corner.face, is_plain: corner.clock == ClockStyle::Windows };
        let (seconds, date) = (corner.shows_seconds, corner.shows_date);
        let note = corner.face.note();
        let font = |size, weight| face_font(&note, size, weight);
        // Only the time gets the weight you picked.
        let big = |size, weight: i32| face_font(&note, size, note.weight(weight as u16) as i32);
        let time = (time::on(&note, seconds, true), true);
        // The way you want the date, or the one that belongs to the clock. There's no room for a long one at the side.
        let day = |usual: &'static str| (time::date(note.date().filter(|_| !is_upright).unwrap_or(usual)), false);
        let side = if is_upright { Side::Middle } else { Side::Right };

        match corner.clock {
            ClockStyle::Big if is_upright => {
                let mut lines = vec![(time::part(&note, 0), true, big(20.0, SEMIBOLD)), (time::part(&note, 1), true, big(20.0, SEMIBOLD))];
                if seconds {
                    lines.push((time::part(&note, 2), true, big(13.0, SEMIBOLD)));
                }
                if date {
                    lines.push((time::date("ddd d"), false, font(10.5, SEMIBOLD)));
                }
                clock.column(paint, 0.0, lines, side);
            }
            ClockStyle::Big => {
                clock.column(paint, 0.0, vec![(time::on(&note, seconds, false), true, big(24.0, SEMIBOLD))], side);
                if date {
                    let next = clock.width + 9.0;
                    let lines = match note.date() {
                        Some(format) => vec![(time::date(format), false, font(12.0, SEMIBOLD))],
                        None => ["dddd", "d MMM"].map(|format| (time::date(format), false, font(11.0, SEMIBOLD))).into(),
                    };
                    clock.column_from_left(paint, next, lines);
                }
            }
            ClockStyle::OneLine if !is_upright => {
                if date {
                    let (text, is_time) = day("ddd d MMM");
                    clock.column(paint, 0.0, vec![(text, is_time, font(13.0, 400))], side);
                }
                let next = if date { clock.width + 8.0 } else { 0.0 };
                clock.column(paint, next, vec![(time.0, time.1, big(13.0, SEMIBOLD))], side);
            }
            ClockStyle::Windows => {
                let mut lines = vec![(time.0, time.1, big(12.0, 400))];
                if date {
                    let (text, is_time) = day("");
                    lines.push((text, is_time, font(12.0, 400)));
                }
                clock.column(paint, 0.0, lines, side);
            }
            _ => {
                let mut lines = vec![(time.0, time.1, big(if is_upright && seconds { 11.0 } else { 14.0 }, BOLD))];
                if date {
                    let (text, is_time) = day(if is_upright { "d MMM" } else { "ddd d MMM" });
                    lines.push((text, is_time, font(11.5, 400)));
                }
                clock.column(paint, 0.0, lines, side);
            }
        }
        // Every column is in the middle from top to bottom.
        clock.height = clock.words.iter().map(|w| w.area.bottom()).fold(0.0, f32::max) - clock.words.iter().map(|w| w.area.y).fold(0.0, f32::min);
        clock
    }

    fn column(&mut self, paint: &Painter, x: f32, lines: Vec<(String, bool, Font)>, side: Side) {
        let sizes: Vec<_> = lines
            .iter()
            .map(|(text, _, font)| {
                let (w, h) = paint.measure(text, *font);
                // Handwriting is very tall. The helper makes its lines just as high as the others too.
                (w, if matches!(font.letters, Letters::Clock(_)) { font.size * 1.33 } else { h })
            })
            .collect();
        let wide = sizes.iter().map(|s| s.0).fold(0.0, f32::max);
        let mut y = -sizes.iter().map(|s| s.1).sum::<f32>() / 2.0;
        for ((text, is_time, font), (w, h)) in lines.into_iter().zip(sizes) {
            let left = match side {
                Side::Middle => (wide - w) / 2.0,
                Side::Right => wide - w,
            };
            self.words.push(Words { text, area: rect(x + left, y, w, h), font, is_time });
            y += h;
        }
        self.width = x + wide;
    }

    fn column_from_left(&mut self, paint: &Painter, x: f32, lines: Vec<(String, bool, Font)>) {
        let first = self.words.len();
        self.column(paint, x, lines, Side::Right);
        self.words[first..].iter_mut().for_each(|w| w.area.x = x);
    }

    /// Draws it with its left side at `x`, around a line at `middle`.
    pub fn draw(&self, paint: &Painter, x: f32, middle: f32, opacity: f32) {
        for w in &self.words {
            // A little wider, so nothing is cut off by rounding
            let area = rect(x + w.area.x, middle + w.area.y, w.area.w + 2.0, w.area.h);
            let ink = if w.is_time {
                time_ink(&self.face, area, opacity, white(1.0))
            } else {
                let opacity = opacity * if self.is_plain { 1.0 } else { 0.82 };
                if self.face.colors_date { time_ink(&self.face, area, opacity, white(1.0)) } else { white(opacity).into() }
            };
            paint.text(&w.text, area, w.font, Align::Left, ink);
        }
    }
}
