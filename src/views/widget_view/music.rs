//! The song that's playing, and its lyrics.

use super::*;
use crate::{
    extras::music::{Button, Motion, Track, tick},
    views::{main_view::cover, song_picture as picture},
};
use std::sync::Arc;

const COVER: f32 = 80.0;

fn button_place(area: Rect, i: usize) -> Rect {
    let x = area.x + 2.0 * EDGE + COVER - 7.0;
    rect(x + i as f32 * 38.0, area.y + EDGE + COVER - 33.0, 32.0, 32.0)
}

/// Returns the button you clicked.
pub(super) fn song(ui: &mut Ui, area: Rect, track: &Option<Track>, look: &Music, shine: Shine) -> Option<Button> {
    let is_playing = track.as_ref().is_some_and(|t| t.is_playing);
    let moves = is_playing && look.motion != Motion::None && !ui.state.is_calm;
    if moves {
        ui.keep_moving();
    }
    draw(ui.paint, area, track, look, shine, moves);
    track.as_ref()?;
    let mut clicked = None;
    let play = if is_playing { "\u{E769}" } else { "\u{E768}" };
    for (i, (name, icon, button)) in [("Back", "\u{E892}", Button::Back), ("Play or pause", play, Button::Play), ("Next", "\u{E893}", Button::Next)].into_iter().enumerate() {
        if icon_button(ui, name, button_place(area, i), icon, if i == 1 { 18.0 } else { 15.0 }) {
            clicked = Some(button);
        }
    }
    clicked
}

/// The same for a small picture, with buttons that are only drawn.
pub(super) fn song_still(paint: &Painter, area: Rect, track: &Option<Track>, look: &Music, shine: Shine) {
    let song = track.clone().or_else(|| Some(Track { title: "Your song".into(), artist: "Its artist".into(), ..Default::default() }));
    draw(paint, area, &song, look, shine, false);
    for (i, icon) in ["\u{E892}", "\u{E769}", "\u{E893}"].into_iter().enumerate() {
        paint.text(icon, button_place(area, i), Font::icons(if i == 1 { 18.0 } else { 15.0 }), Align::Center, WORDS);
    }
}

fn draw(paint: &Painter, area: Rect, track: &Option<Track>, look: &Music, shine: Shine, moves: bool) {
    let now = tick() as f64 / 1000.0;
    let color = track.as_ref().and_then(|t| t.color).unwrap_or(shine.0);
    let place = rect(area.x + EDGE, area.y + EDGE - 3.0, COVER, COVER);
    if look.motion == Motion::Pulse && moves {
        picture::pulse(paint, place, 8.0, color, now);
    }
    let small = cover(paint, track);
    picture::moving_cover(paint, place, 8.0, small.as_ref(), look.motion == Motion::Record, if moves { now } else { 0.0 });
    let x = area.x + 2.0 * EDGE + COVER;
    let wide = area.right() - EDGE - x;
    let Some(track) = track else {
        paint.text("Nothing is playing", rect(x, area.y, wide, area.h), Font::new(14.0), Align::Left, LESS);
        return;
    };
    let mut room = wide;
    if look.motion == Motion::Bars {
        const BARS: f32 = 22.0;
        room -= BARS + 8.0;
        picture::bars(paint, rect(area.right() - EDGE - BARS, area.y + EDGE - 1.0, BARS, 16.0), color, track.is_playing.then_some(now));
    }
    paint.text(&track.title, rect(x, area.y + EDGE - 4.0, room, 22.0), Font::semibold(15.0), Align::Left, WORDS);
    paint.text(&track.artist, rect(x, area.y + EDGE + 18.0, room, 20.0), Font::new(13.0), Align::Left, LESS);
    if track.spot.length > 0 {
        let at = track.now();
        let time = |ms: i32| format!("{}:{:02}", ms / 60_000, ms / 1000 % 60);
        let words = format!("{} / {}", time(at), time(track.spot.length));
        paint.text(&words, rect(x + 114.0, button_place(area, 0).y, wide - 114.0, 32.0), Font::new(11.0), Align::Right, white(0.6));
        let line = rect(area.x + EDGE, area.bottom() - 10.0, area.w - 2.0 * EDGE, 3.0);
        paint.fill(line, 1.5, EMPTY);
        let part = (at as f32 / track.spot.length as f32).clamp(0.0, 1.0);
        paint.fill(rect(line.x, line.y, (line.w * part).max(3.0), line.h), 1.5, shine.across(line));
    }
}

// ---- Lyrics ----

/// The lines of a song, that move up one by one
#[derive(Default)]
pub(super) struct Reel {
    /// The line in the middle. In between two numbers while it moves.
    at: f32,
    song: String,
}

impl Reel {
    pub(super) fn draw(&mut self, ui: &mut Ui, area: Rect, track: &Option<Track>, shine: Shine) {
        let Some(track) = track else { return say(ui.paint, area, "Nothing is playing", "Play a song, and its words show up here.") };
        let Some(verses) = &track.lyrics else { return say(ui.paint, area, &track.title, "No lyrics for this one.") };
        // Before the first line there's nothing in the middle yet.
        let to = track.verse.map_or(-1.0, |v| v as f32);
        let is_far = (to - self.at).abs() > 6.0;
        if self.song != track.title || is_far || ui.state.is_calm {
            (self.at, self.song) = (to, track.title.clone());
        } else if (to - self.at).abs() > 0.002 {
            self.at += (to - self.at) * (1.0 - (-ui.seconds() * 9.0).exp());
            ui.keep_moving();
        } else {
            self.at = to;
        }
        let now = track.now();
        let sung = track.sung().map_or(0.0, |v| ((now - v.at) as f32 / v.length.max(1) as f32).clamp(0.0, 1.0));
        if track.is_playing && sung < 1.0 && track.verse.is_some() {
            ui.keep_moving();
        }
        reel(ui.paint, area, verses, self.at, sung, shine);
    }
}

fn say(paint: &Painter, area: Rect, words: &str, more: &str) {
    let inner = area.inset_by(EDGE, 0.0);
    paint.text(words, rect(inner.x, area.middle() - 26.0, inner.w, 28.0), Font::semibold(18.0), Align::Center, WORDS);
    paint.text(more, rect(inner.x, area.middle() + 4.0, inner.w, 22.0), Font::new(13.0), Align::Center, LESS);
}

fn reel(paint: &Painter, area: Rect, verses: &[crate::extras::online::Verse], at: f32, sung: f32, shine: Shine) {
    const APART: f32 = 36.0;
    const BIG: f32 = 25.0;
    /// The others compared to the one in the middle
    const SMALL: f32 = 0.66;
    let inner = area.inset_by(EDGE + 2.0, 0.0);
    let first = (at.floor() as i32 - 3).max(0);
    let middle_x = area.x + area.w / 2.0;
    for i in first..=(at.ceil() as i32 + 3) {
        let Some(verse) = verses.get(i as usize) else { break };
        let off = i as f32 - at;
        let near = (1.0 - off.abs()).clamp(0.0, 1.0);
        let near = near * near * (3.0 - 2.0 * near);
        // A gap in the song
        let words = if verse.text.is_empty() { "\u{266A}" } else { &verse.text };
        let font = paint.fitted(words, Font::semibold(BIG), inner.w);
        let zoom = SMALL.max(SMALL * BIG / font.size).min(1.0);
        let zoom = zoom + (1.0 - zoom) * near;
        let y = area.middle() + off * APART + off.signum() * (off.abs().min(1.0)) * 5.0;
        let place = rect(inner.x, y - 22.0, inner.w, 44.0);
        // They fade away at the top and the bottom.
        let to_edge = ((area.h / 2.0 - (y - area.middle()).abs() - 8.0) / 16.0).clamp(0.0, 1.0);
        let seen = (1.0 - (off.abs() - 1.0).max(0.0) * 0.55).clamp(0.0, 1.0) * to_edge;
        paint.turned(0.0, zoom, (middle_x, y), || {
            if near > 0.02 {
                paint.light_around(words, place, font, Align::Center, shine.0.with(0.75 * near), 8.0);
            }
            if near > 0.5 {
                let wide = paint.measure(words, font).0;
                picture::sung_words(paint, words, rect(middle_x - wide / 2.0, place.y, wide + 2.0, place.h), font, sung, shine.0, 1.0);
            } else {
                paint.text(words, place, font, Align::Center, white((0.5 * seen + 0.2 * near) * to_edge));
            }
        });
    }
}

pub(super) fn lyrics_sample(paint: &Painter, area: Rect, shine: Shine) {
    use crate::extras::online::Verse;
    let verses = ["Every light is on", "Blue across the taskbar", "The windows shine tonight", "Until the night is gone", "And we sing along"];
    let verses: Arc<Vec<Verse>> = Arc::new(verses.map(|text| Verse { at: 0, length: 1, text: text.into() }).into());
    reel(paint, area, &verses, 2.0, 0.62, shine);
}
