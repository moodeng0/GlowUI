//! The song on the taskbar.

use super::*;
use crate::{
    extras::music::{Motion, Side, WIDTH},
    views::window_picture,
};

/// The small picture of a song, kept as long as it's shown.
pub fn cover(paint: &Painter, track: &Option<crate::extras::music::Track>) -> Option<Picture> {
    let path = track.as_ref()?.cover.as_ref()?;
    paint.keep(("cover", path), || paint.read_picture(&std::fs::read(path).map_err(|e| windows_core::Error::from(e))?, 192))
}

impl MainView {
    pub(super) fn draw_music(&mut self, ui: &mut Ui, area: Rect) -> f32 {
        const PICTURE: f32 = 190.0;
        let (x, w, mut y) = (area.x, area.w, area.y);
        let track = self.workers.player.now();
        window_picture::song_bar(ui, &self.wallpaper, rect(x, y, w, PICTURE), &self.draft.look, &self.draft.music, &track);
        y += PICTURE + 18.0;

        let music = &mut self.draft.music;
        ui.switch_row(rect(x, y, w, ROW), "\u{E8D6}", "Show your song on the taskbar", "It's only there while something plays", &mut music.is_on);
        y += ROW + 20.0;
        let wide = (w - GAP) / 2.0;
        let rows = |ui: &mut Ui, y: &mut f32, rows: Vec<(&str, &str, &str, &mut bool)>| {
            let count = rows.len();
            for (i, (icon, name, words, value)) in rows.into_iter().enumerate() {
                let wide = if i + 1 == count && count % 2 == 1 { w } else { wide };
                ui.switch_row(rect(x + (i % 2) as f32 * (wide + GAP), *y + (i / 2) as f32 * (ROW + GAP), wide, ROW), icon, name, words, value);
            }
            *y += count.div_ceil(2) as f32 * (ROW + GAP);
        };
        ui.enabled(music.is_on, |ui| {
            ui.heading("Animation", "", x, y, w);
            y += 30.0;
            let words = Motion::ALL.map(|(_, name)| name);
            let room = ui.choices_width(&words);
            let place = ui.row(rect(x, y, w, ROW), "\u{E9D9}", "While a song plays", "Record and Pulse need the cover", room);
            if let Some(i) = ui.choices("Animation", rect(place.x, place.middle() - 16.0, place.w, 32.0), &words, music.motion as usize) {
                music.motion = Motion::ALL[i].0;
                // Picking one should always do something you can see.
                music.shows_cover |= matches!(music.motion, Motion::Record | Motion::Pulse);
            }
            y += ROW + GAP;
            rows(ui, &mut y, vec![("\u{E8AB}", "Sliding words", "Long names slide by", &mut music.slides), ("\u{E9D2}", "Progress line", "How far the song is", &mut music.shows_line)]);
            let place = ui.row(rect(x, y, w, ROW), "\u{E790}", "Color", "For everything that moves or glows", 260.0);
            if let Some(i) = ui.choices("Color of the music", rect(place.x, place.middle() - 16.0, place.w, 32.0), &["From the cover", "Your own"], music.has_own_color as usize) {
                music.has_own_color = i == 1;
            }
            y += ROW + GAP;
            if music.has_own_color {
                self.pickers.music.set(music.color);
                if let Some(color) = self.pickers.music.draw(ui, x, y + 6.0, 330.0) {
                    music.color = color;
                }
                y += ColorPicker::HEIGHT + 14.0;
            }

            y += 14.0;
            ui.heading("Lyrics", "These come from the internet", x, y, w);
            y += 30.0;
            ui.switch_row(rect(x, y, w, ROW), "\u{E8BD}", "Show the lyrics", "Below the name, line by line. GlowUI looks up the song at lrclib.net.", &mut music.shows_lyrics);
            y += ROW + GAP;
            ui.enabled(music.shows_lyrics, |ui| _ = ui.switch_row(rect(x, y, w, ROW), "\u{E706}", "Glowing lyrics", "Soft light around the words", &mut music.lyrics_glow));
            y += ROW + GAP;
            if music.shows_lyrics && music.is_on && track.as_ref().is_some_and(|t| t.lyrics.is_none()) {
                ui.label("Not every song has them. Then you see the artist.", rect(x + 4.0, y, w, 20.0), SOFT);
                y += 26.0;
            }

            y += 14.0;
            ui.heading("Look", "", x, y, w);
            y += 30.0;
            let place = ui.row(rect(x, y, w, ROW), "\u{E90E}", "Place", "", 260.0);
            let chosen = if music.side == Side::Start { 0 } else { 1 };
            if let Some(i) = ui.choices("Place", rect(place.x, place.middle() - 16.0, place.w, 32.0), &["Left", "Next to the clock"], chosen) {
                music.side = [Side::Start, Side::End][i];
            }
            y += ROW + GAP;
            let hint = if music.slides { "Longer ones slide by" } else { "Longer ones end in dots" };
            let place = ui.row(rect(x, y, w, ROW), "\u{E8AB}", "Room for the words", hint, 260.0);
            ui.named_slider("Room", rect(place.x, place.middle() - 12.0, place.w, 24.0), 0.0, &mut music.width, WIDTH, 10.0, whole);
            y += ROW + GAP;
            rows(
                ui,
                &mut y,
                vec![
                    ("\u{E91B}", "Cover", "The picture of the song", &mut music.shows_cover),
                    ("\u{E77B}", "Artist", "Below the name", &mut music.shows_artist),
                    ("\u{E768}", "Buttons", "Back, pause and next", &mut music.shows_buttons),
                    ("\u{E8D6}", "Only Spotify", "Ignores videos in your browser", &mut music.only_spotify),
                    ("\u{E7F4}", "Only on the main screen", "If you have more than one", &mut music.only_main_screen),
                ],
            );
        });
        y - area.y
    }
}
