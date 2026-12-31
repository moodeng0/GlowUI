//! Four kinds of clocks, and the calendar.

use super::*;
use crate::{
    extras::widgets::{ClockWidget, Dial, month},
    taskbar::{look::TimeColor, notes},
    views::clock_picture::{face_font, time_ink},
};

/// Numbers that roll up when they change
#[derive(Default)]
struct Roll {
    now: Vec<char>,
    before: Vec<char>,
    /// How far it is, from 0 to 1
    part: f32,
}

impl Roll {
    fn show(&mut self, ui: &mut Ui, words: &str) {
        const SECONDS: f32 = 0.38;
        let new: Vec<char> = words.chars().collect();
        if new != self.now {
            // The first time there's nothing to roll away.
            self.part = if self.now.is_empty() || ui.state.is_calm { 1.0 } else { 0.0 };
            self.before = std::mem::replace(&mut self.now, new);
        }
        if self.part < 1.0 {
            self.part = (self.part + ui.seconds() / SECONDS).min(1.0);
            ui.keep_moving();
        }
    }
}

/// Draws the time. The numbers that just changed come from below, and the old ones leave at the top.
fn draw_time(paint: &Painter, words: &str, area: Rect, font: Font, align: Align, ink: Ink, roll: Option<&Roll>) {
    let moving = roll.filter(|r| r.part < 1.0 && r.now.iter().copied().eq(words.chars()));
    let Some(roll) = moving else { return paint.text(words, area, font, align, ink) };
    let (wide, _) = paint.measure(words, font);
    let left = match align {
        Align::Left => area.x,
        Align::Center => area.x + (area.w - wide) / 2.0,
        Align::Right => area.right() - wide,
    };
    let part = 1.0 - (1.0 - roll.part).powi(3);
    let far = font.size * 0.62;
    let mut done = String::new();
    for (i, &new) in roll.now.iter().enumerate() {
        let x = left + paint.measure(&done, font).0;
        done.push(new);
        let room = rect(x, area.y, paint.measure(&done, font).0 - (x - left) + 4.0, area.h);
        // From the end, so "9:59" and "10:00" have their minutes in the same place.
        let old = (roll.before.len() + i).checked_sub(roll.now.len()).and_then(|i| roll.before.get(i)).copied();
        if old == Some(new) {
            paint.text(&new.to_string(), room, font, Align::Left, ink.clone());
            continue;
        }
        paint.inside(room, 0.01, 1.0 - part, || {
            if let Some(old) = old {
                paint.text(&old.to_string(), room.shift(0.0, -far * part), font, Align::Left, ink.clone());
            }
        });
        paint.inside(room, 0.01, part, || paint.text(&new.to_string(), room.shift(0.0, far * (1.0 - part)), font, Align::Left, ink.clone()));
    }
}

/// What a clock remembers
#[derive(Default)]
pub struct ClockParts {
    roll: Roll,
    second_roll: Roll,
    /// Where the hand for the seconds is while it jumps, in seconds of an hour
    hand: Option<f32>,
}

impl ClockParts {
    pub(super) fn draw(&mut self, ui: &mut Ui, area: Rect, clock: &ClockWidget, shine: Shine) {
        let note = clock.face.note();
        let (first, second) = match clock.dial {
            Dial::Tall => (time::part(&note, 0), time::part(&note, 1)),
            Dial::Ring => (time::on(&note, false, false), String::new()),
            _ => (time::on(&note, clock.shows_seconds, false), String::new()),
        };
        self.roll.show(ui, &first);
        self.second_roll.show(ui, &second);
        // One jump every second, like a clock on the wall
        let (_, minutes, _) = time::exactly();
        let to = (minutes * 60.0).floor();
        let mut hand = self.hand.unwrap_or(to);
        if to < hand - 1800.0 {
            hand -= 3600.0; // the next hour
        }
        if (to - hand).abs() < 0.01 || to - hand > 5.0 || ui.state.is_calm {
            hand = to;
        } else {
            hand += (to - hand) * (1.0 - (-ui.seconds() * 16.0).exp());
            ui.keep_moving();
        }
        self.hand = Some(hand);
        draw(ui.paint, area, clock, shine, hand, Some((&self.roll, &self.second_roll)));
    }
}

/// For the pictures, where nothing moves
pub(super) fn still(paint: &Painter, area: Rect, clock: &ClockWidget, shine: Shine) {
    draw(paint, area, clock, shine, (time::exactly().1 * 60.0).floor(), None);
}

fn draw(paint: &Painter, area: Rect, clock: &ClockWidget, shine: Shine, hand: f32, rolls: Option<(&Roll, &Roll)>) {
    let face = &clock.face;
    // The size of the whole widget has its own slider.
    let note = notes::Face { bigger: 0, ..face.note() };
    let big = |size: f32| face_font(&note, size, note.weight(600) as i32);
    let small = |size: f32| face_font(&note, size, 400);
    let date = |usual: &str| time::date(note.date().unwrap_or(usual));
    let glow = |words: &str, at: Rect, font: Font, align: Align| {
        let color = match face.colors {
            TimeColor::Usual => return,
            TimeColor::Glow => rgb(0x2FA8FF),
            TimeColor::Own => face.color,
            TimeColor::Two => mix(face.color, face.color2, 0.5),
        };
        paint.light_around(words, at, font, align, color.with(0.5), 9.0);
    };
    let date_ink = |at: Rect| if face.colors_date { time_ink(face, at, 0.95, WORDS) } else { LESS.into() };
    let say = |words: &str, at: Rect, font: Font, align: Align, roll: Option<&Roll>| {
        let font = paint.fitted(words, font, at.w);
        // The colors go over the words, not over the empty place next to them.
        let wide = paint.measure(words, font).0.min(at.w);
        let around = if align == Align::Center { rect(at.x + (at.w - wide) / 2.0, at.y, wide, at.h) } else { rect(at.x, at.y, wide, at.h) };
        glow(words, at, font, align);
        draw_time(paint, words, at, font, align, time_ink(face, around, 1.0, WORDS), roll);
    };
    let (x, y) = (area.x + area.w / 2.0, area.y + area.h / 2.0);
    match clock.dial {
        Dial::Digital => {
            let lift = if clock.shows_date { 0.0 } else { 16.0 };
            say(&time::on(&note, clock.shows_seconds, false), rect(area.x + EDGE, area.y + 12.0 + lift, area.w - 2.0 * EDGE, 64.0), big(54.0), Align::Left, rolls.map(|r| r.0));
            if clock.shows_date {
                let at = rect(area.x + EDGE + 2.0, area.y + 80.0, area.w - 2.0 * EDGE, 24.0);
                paint.text(&date("dddd, d MMMM"), at, small(15.0), Align::Left, date_ink(at));
            }
        }
        Dial::Tall => {
            let inner = area.inset_by(8.0, 0.0);
            let lift = if clock.shows_date { 0.0 } else { 12.0 };
            say(&time::part(&note, 0), rect(inner.x, area.y + 8.0 + lift, inner.w, 80.0), big(82.0), Align::Center, rolls.map(|r| r.0));
            let at = rect(inner.x, area.y + 80.0 + lift, inner.w, 80.0);
            let words = time::part(&note, 1);
            if face.colors == TimeColor::Usual {
                let font = paint.fitted(&words, big(82.0), at.w);
                draw_time(paint, &words, at, font, Align::Center, shine.corner(at.inset_by(16.0, 8.0)), rolls.map(|r| r.1));
            } else {
                say(&words, at, big(82.0), Align::Center, rolls.map(|r| r.1));
            }
            if clock.shows_seconds {
                let line = rect(area.x + 26.0, area.y + 166.0 + lift, area.w - 52.0, 3.0);
                paint.fill(line, 1.5, EMPTY);
                paint.fill(rect(line.x, line.y, line.w * (hand.rem_euclid(60.0) / 59.0).min(1.0), line.h), 1.5, shine.across(line));
            }
            if clock.shows_date {
                let at = rect(area.x + 8.0, area.y + 176.0, area.w - 16.0, 24.0);
                paint.text(&date("ddd d MMM"), at, small(14.0), Align::Center, date_ink(at));
            }
        }
        Dial::Ring => {
            // The minute fills up, or the hour if you don't want to see seconds.
            let part = if clock.shows_seconds { hand.rem_euclid(60.0) / 60.0 } else { hand.rem_euclid(3600.0) / 3600.0 };
            let ring = rect(x - 83.0, y - 83.0, 166.0, 166.0);
            paint.ring(x, y, ring.w, 6.0, EMPTY);
            arc(paint, (x, y), ring.w, 6.0, part.max(0.002), shine.down(ring));
            let turn = (part - 0.25) * std::f32::consts::TAU;
            let end = (x + turn.cos() * 80.0, y + turn.sin() * 80.0);
            paint.dot(end.0, end.1, 26.0, Ink::Round { stops: vec![(0.0, shine.0.with(0.55)), (1.0, shine.0.with(0.0))], middle: end, size: (13.0, 13.0) });
            paint.dot(end.0, end.1, 10.0, white(1.0));
            let lift = if clock.shows_date { -10.0 } else { 0.0 };
            say(&time::on(&note, false, false), rect(x - 62.0, y - 26.0 + lift, 124.0, 52.0), big(42.0), Align::Center, rolls.map(|r| r.0));
            if clock.shows_date {
                let at = rect(x - 60.0, y + 20.0, 120.0, 20.0);
                paint.text(&date("ddd d MMM"), at, paint.fitted(&date("ddd d MMM"), small(13.0), at.w), Align::Center, date_ink(at));
            }
        }
        Dial::Hands => {
            let point = |turn: f32, far: f32| {
                let a = (turn - 0.25) * std::f32::consts::TAU;
                (x + a.cos() * far, y + a.sin() * far)
            };
            for i in 0..60 {
                let (at, is_big) = (point(i as f32 / 60.0, 82.0), i % 5 == 0);
                paint.dot(at.0, at.1, if is_big { 4.0 } else { 2.0 }, white(if is_big { 0.85 } else { 0.35 }));
            }
            for (i, number) in ["12", "3", "6", "9"].into_iter().enumerate() {
                let at = point(i as f32 / 4.0, 65.0);
                paint.text(number, rect(at.0 - 20.0, at.1 - 14.0, 40.0, 28.0), big(18.0), Align::Center, WORDS);
            }
            if clock.shows_date {
                let at = rect(x - 34.0, y + 22.0, 68.0, 20.0);
                let words = date("ddd d");
                paint.text(&words, at, paint.fitted(&words, small(12.0), at.w), Align::Center, date_ink(at));
            }
            let (hours, minutes, _) = time::exactly();
            let ink = time_ink(face, area.inset(40.0), 1.0, WORDS);
            for (turn, far, thick) in [(hours / 12.0, 40.0, 6.0), (minutes / 60.0, 62.0, 4.0)] {
                let ends = [point(turn, -9.0), point(turn, far)];
                paint.line(&ends.map(|(x, y)| (x, y + 1.5)), thick + 1.5, black(0.22));
                paint.line(&ends, thick, ink.clone());
            }
            if clock.shows_seconds {
                let turn = hand / 60.0;
                paint.line(&[point(turn, -15.0), point(turn, 70.0)], 1.8, shine.0);
            }
            paint.dot(x, y, 11.0, if clock.shows_seconds { shine.0 } else { WORDS });
            paint.dot(x, y, 4.0, rgb(0x10131A));
        }
    }
}

pub(super) fn calendar(paint: &Painter, area: Rect, shine: Shine) {
    let (year, now, today) = time::today();
    heading(paint, area, &time::date("MMMM"), &year.to_string());
    let on_monday = time::week_starts_on_monday();
    let mut names = time::weekdays();
    if !on_monday {
        names.rotate_right(1);
    }
    let rows = month(year, now, on_monday);
    let step = (area.w - 2.0 * EDGE + 8.0) / 7.0;
    let left = area.x + EDGE - 4.0;
    for (i, name) in names.iter().enumerate() {
        paint.text(name, rect(left + i as f32 * step, area.y + 40.0, step, 18.0), Font::new(11.0), Align::Center, white(0.55));
    }
    // Six rows are a bit closer together than five.
    let high = (area.bottom() - 10.0 - area.y - 60.0) / rows.len().max(5) as f32;
    for (y, row) in rows.iter().enumerate() {
        for (x, &day) in row.iter().enumerate().filter(|(_, day)| **day != 0) {
            let place = rect(left + x as f32 * step, area.y + 60.0 + y as f32 * high, step, high);
            let is_today = day == today;
            if is_today {
                let spot = rect(place.x + place.w / 2.0 - 13.0, place.middle() - 13.0, 26.0, 26.0);
                light_behind(paint, spot, shine);
                paint.fill(spot, 13.0, shine.corner(spot));
            }
            let (font, color) = if is_today { (Font::semibold(12.5), shine.words()) } else { (Font::new(12.5), WORDS) };
            paint.text(&day.to_string(), place, font, Align::Center, color);
        }
    }
}

/// A bit of light around something round
fn light_behind(paint: &Painter, spot: Rect, shine: Shine) {
    super::super::light(paint, spot.inset(-9.0), shine.middle(), 0.5);
}
