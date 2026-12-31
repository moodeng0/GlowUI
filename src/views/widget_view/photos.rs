//! Your own pictures, one after the other.

use super::*;
use std::{path::{Path, PathBuf}, time::Instant};

const SECONDS: u64 = 25;

#[derive(Default)]
pub(super) struct Show {
    at: usize,
    before: Option<usize>,
    /// How far the new one is there, from 0 to 1
    fade: f32,
    since: Option<Instant>,
}

impl Show {
    pub(super) fn draw(&mut self, ui: &mut Ui, area: Rect, photos: &[PathBuf]) {
        let since = *self.since.get_or_insert_with(Instant::now);
        let mut goes_on = photos.len() > 1 && since.elapsed().as_secs() >= SECONDS;
        // The button comes last, because the pictures are below it. But it has to work before them.
        let button = rect(area.right() - 38.0, area.bottom() - 38.0, 28.0, 28.0);
        let me = id("Next picture");
        let mut over = 0.0;
        if photos.len() > 1 {
            let touch = ui.touch(me, button, Pointer::Hand);
            ui.describe(me, Role::Button, "Next picture", button, String::new(), false);
            over = ui.glide(me ^ 2, touch.is_over as u8 as f32, 18.0);
            goes_on |= touch.is_clicked;
        }
        if goes_on {
            (self.before, self.at) = (Some(self.at), (self.at + 1) % photos.len());
            (self.fade, self.since) = (0.0, Some(Instant::now()));
        }
        if self.before.is_some() {
            self.fade += ui.seconds() / 0.9;
            ui.keep_moving();
            if self.fade >= 1.0 || ui.state.is_calm {
                self.before = None;
            }
        }
        let shown = photos.get(self.at).or(photos.first());
        let Some(shown) = shown.and_then(|p| read(ui.paint, area, p)) else { return nothing(ui.paint, area, photos.is_empty()) };
        match self.before.and_then(|i| read(ui.paint, area, photos.get(i)?)) {
            Some(old) => {
                let part = self.fade.clamp(0.0, 1.0);
                ui.paint.cover(&old, area, 1.0);
                ui.paint.cover(&shown, area, part * part * (3.0 - 2.0 * part));
            }
            None => ui.paint.cover(&shown, area, 1.0),
        }
        if photos.len() > 1 {
            let (x, y) = (button.x + 14.0, button.middle());
            ui.paint.dot(x, y, 28.0, black(0.28 + 0.22 * over));
            ui.paint.text("\u{E76C}", button, Font::icons(11.0), Align::Center, white(0.75 + 0.25 * over));
        }
    }
}

fn read(paint: &Painter, area: Rect, path: &Path) -> Option<Picture> {
    let wide = (area.w * paint.scale * 1.4).ceil() as u32;
    paint.keep(("photo", path, wide), || paint.read_picture(&std::fs::read(path).map_err(windows_core::Error::from)?, wide))
}

fn nothing(paint: &Painter, area: Rect, has_none: bool) {
    paint.text("\u{E91B}", rect(area.x, area.middle() - 40.0, area.w, 40.0), Font::icons(30.0), Align::Center, LESS);
    let words = if has_none { "Pick your pictures in GlowUI" } else { "This picture is gone" };
    paint.text(words, rect(area.x, area.middle() + 8.0, area.w, 22.0), Font::new(13.0), Align::Center, LESS);
}

pub(super) fn still(paint: &Painter, area: Rect, photos: &[PathBuf]) {
    match photos.first().and_then(|p| read(paint, area, p)) {
        Some(picture) => paint.cover(&picture, area, 1.0),
        None => {
            // Hills at sunset, drawn here so there's no picture to carry around
            paint.fill(area, 0.0, Ink::down(area, &[(0.0, rgb(0x2B2F77)), (0.55, rgb(0xC65B7C)), (1.0, rgb(0xFFB35C))]));
            paint.dot(area.x + area.w * 0.66, area.y + area.h * 0.56, 46.0, rgb(0xFFE7A8));
            for (x, y, w, color) in [(0.1, 1.15, 1.1, 0x5B2A63), (0.85, 1.2, 1.2, 0x45205A), (0.4, 1.32, 1.5, 0x2A153F)] {
                let (w, h) = (area.w * w, area.h * 0.95);
                paint.oval(rect(area.x + area.w * x - w / 2.0, area.y + area.h * y - h / 2.0, w, h), rgb(color));
            }
        }
    }
}
