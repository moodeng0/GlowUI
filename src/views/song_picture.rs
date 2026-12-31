//! What moves while a song plays, for the widgets and for the pictures. The helper does the same on the real taskbar.

use super::window_picture;
use crate::ui::paint::*;
use std::f64::consts::TAU;

/// Small bars that dance. Without a time they lie still.
pub fn bars(paint: &Painter, area: Rect, color: Color, now: Option<f64>) {
    const COUNT: usize = 5;
    let step = area.w / COUNT as f32;
    for i in 0..COUNT {
        // Every bar has its own beat, so they never all do the same.
        let beat = [1.55, 2.1, 1.25, 1.85, 1.4][i];
        let part = now.map_or(0.0, |now| {
            let one = (now * beat * TAU * 0.5 + i as f64 * 1.7).sin().abs();
            let two = (now * beat * TAU * 0.83 + i as f64 * 0.9).sin().abs();
            0.55 * one + 0.45 * two
        });
        let tall = 3.0 + (area.h - 3.0) * part as f32;
        let wide = (step * 0.62).max(2.0);
        let bar = rect(area.x + i as f32 * step + (step - wide) / 2.0, area.bottom() - tall, wide, tall);
        paint.fill(bar, wide / 2.0, color);
    }
}

/// Rings that leave the cover and fade away
pub fn pulse(paint: &Painter, area: Rect, round: f32, color: Color, now: f64) {
    const SECONDS: f64 = 1.9;
    let far = area.w * 0.17;
    for start in [0.0, 0.5] {
        let part = ((now / SECONDS + start) % 1.0) as f32;
        let out = far * (1.0 - (1.0 - part) * (1.0 - part));
        paint.outline(area.inset(-out), round + out * 0.8, 1.6, color.with(0.75 * (1.0 - part)));
    }
}

/// The cover. As a record it's round, has a hole, and turns.
pub fn moving_cover(paint: &Painter, area: Rect, round: f32, picture: Option<&Picture>, is_record: bool, now: f64) {
    if !is_record {
        return window_picture::cover(paint, area, round, picture);
    }
    const SECONDS: f64 = 6.0;
    let middle = (area.x + area.w / 2.0, area.middle());
    let turn = (now / SECONDS % 1.0) as f32 * 360.0;
    paint.turned(turn, 1.0, middle, || window_picture::cover(paint, area, area.w / 2.0, picture));
    paint.dot(middle.0, middle.1, area.w * 0.3, black(0.42));
    paint.dot(middle.0, middle.1, area.w * 0.12, rgb(0x10131A));
    paint.ring(middle.0, middle.1, area.w * 0.3, 1.0, white(0.35));
}

/// Words that fill up with light while they're sung. `area` has to be as wide as the words.
pub fn sung_words(paint: &Painter, words: &str, area: Rect, font: Font, part: f32, color: Color, strength: f32) {
    const SOFT: f32 = 0.04;
    let edge = part * (1.0 + 2.0 * SOFT) - SOFT;
    let bright = super::widget_view::mix(white(1.0), color, 0.28).with(strength);
    let stops = [((edge - SOFT).clamp(0.0, 1.0), bright), ((edge + SOFT).clamp(0.001, 1.0), white(0.5 * strength))];
    paint.text(words, area, font, Align::Left, if part >= 1.0 { bright.into() } else { Ink::across(area, &stops) });
}
