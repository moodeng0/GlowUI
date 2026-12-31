//! Which widgets are on your desktop, and how each of them looks.

use super::*;
use crate::{
    app::Pictures,
    extras::widgets::{Dial, Kind, SIZE},
    system,
    views::widget_view,
};

impl MainView {
    pub(super) fn draw_widgets(&mut self, ui: &mut Ui, area: Rect) -> f32 {
        const HIGH: f32 = 176.0;
        const COLUMNS: usize = 4;
        let (x, w, mut y) = (area.x, area.w, area.y);
        let wide = (w - 12.0 * (COLUMNS - 1) as f32) / COLUMNS as f32;
        for (i, (kind, name, words)) in Kind::ALL.into_iter().enumerate() {
            let place = rect(x + (i % COLUMNS) as f32 * (wide + 12.0), y + (i / COLUMNS) as f32 * (HIGH + 12.0), wide, HIGH);
            let mut is_on = self.draft.widgets.has(kind);
            let (look, song) = (&self.draft.widgets, &self.draft.music);
            if ui.pick_card(name, words, place, &mut is_on, |ui, at| widget_view::small(ui, &self.wallpaper, at, kind, look, song, &self.workers)) {
                self.draft.widgets.switch(kind);
            }
        }
        y += Kind::ALL.len().div_ceil(COLUMNS) as f32 * (HIGH + 12.0) + 12.0;

        // Only what you can see gets more choices.
        let mut has_more = false;
        for (kind, draw) in [(Kind::Clock, Self::draw_clock_widget as fn(&mut Self, &mut Ui, f32, f32, f32) -> f32), (Kind::Weather, Self::draw_weather_widget), (Kind::Photos, Self::draw_photo_widget)] {
            if self.draft.widgets.has(kind) {
                y += draw(self, ui, x, y, w) + 16.0;
                has_more = true;
            }
        }
        if !has_more && self.draft.widgets.list.is_empty() {
            ui.label("Click the ones you want. Clock, Weather and Photos have more choices once they're on.", rect(x, y, w, 20.0), SOFT);
            y += 34.0;
        }

        let look = &mut self.draft.widgets;
        let half = (w - 24.0) / 2.0;
        let top = y;
        ui.heading("Look", "For all of them", x, y, half);
        y += 30.0;
        ui.switch_row(rect(x, y, half, ROW), "\u{E727}", "Blur", "Softens your wallpaper behind them", &mut look.blurs);
        y += ROW + GAP;
        ui.switch_row(rect(x, y, half, ROW), "\u{E72E}", "Lock them in place", "So you can't move one by accident", &mut look.is_locked);
        y += ROW + GAP;
        let place = ui.row(rect(x, y, half, ROW), "\u{E740}", "Size", "", 200.0);
        ui.named_slider("Size of widgets", rect(place.x, place.middle() - 12.0, place.w, 24.0), 0.0, &mut look.size, SIZE, 0.1, percent);
        y += ROW + 20.0;

        ui.heading("Screens", "", x, y, half);
        y += 30.0;
        let count = self.screens;
        let words = if count > 1 { "The same ones in the same places" } else { "You have one now. This is for when you plug in another." };
        ui.switch_row(rect(x, y, half, ROW), "\u{E7F4}", "On all of your screens", words, &mut look.is_everywhere);
        y += ROW + GAP;
        if count > 1 {
            let names: Vec<String> = (0..count.min(4)).map(|i| if i == 0 { "Main".to_string() } else { format!("{}", i + 1) }).collect();
            let names: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
            let room = ui.choices_width(&names).min(half * 0.55);
            let place = ui.row(rect(x, y, half, ROW), "\u{E78B}", "New ones start on", "", room);
            if let Some(i) = ui.choices("Screen", rect(place.x, place.middle() - 16.0, place.w, 32.0), &names, look.screen.min(names.len() - 1)) {
                look.screen = i;
            }
            y += ROW + GAP;
        }
        if ui.link_row(rect(x, y, half, ROW), "\u{E8CB}", "Put them back in a row", "On the right side of the screen, right away", None) {
            ui.wish(Wish::TidyWidgets);
        }
        y += ROW + GAP;

        let (x, mut y2) = (x + half + 24.0, top);
        ui.heading("Color", "", x, y2, half);
        y2 += 30.0;
        if let Some(i) = ui.choices("Color of", rect(x, y2, half, 32.0), &["Glass", "Light", "Second light"], self.widget_color) {
            self.widget_color = i;
        }
        y2 += 44.0;
        ui.enabled(self.widget_color == 0, |ui| _ = ui.named_slider("Strength", rect(x, y2, half, 24.0), 66.0, &mut look.tint, (0.0, 1.0), 0.02, percent));
        y2 += 34.0;
        let color = [&mut look.color, &mut look.accent, &mut look.accent2].into_iter().nth(self.widget_color);
        if let Some(color) = color {
            self.pickers.widgets.set(*color);
            if let Some(new) = self.pickers.widgets.draw(ui, x, y2, half) {
                *color = new;
            }
        }
        y.max(y2 + ColorPicker::HEIGHT) - area.y
    }

    fn draw_clock_widget(&mut self, ui: &mut Ui, x: f32, top: f32, w: f32) -> f32 {
        const HIGH: f32 = 168.0;
        let mut y = top;
        ui.heading("Clock", "This one doesn't change the clock on your taskbar", x, y, w);
        y += 32.0;
        let wide = (w - 36.0) / 4.0;
        for (i, (dial, name)) in Dial::ALL.into_iter().enumerate() {
            let place = rect(x + i as f32 * (wide + 12.0), y, wide, HIGH);
            let mut shown = self.draft.widgets.clone();
            shown.clock.dial = dial;
            if ui.card(name, "", place, dial == self.draft.widgets.clock.dial, |ui, at| widget_view::small_clock(ui, &self.wallpaper, at, &shown)) {
                self.draft.widgets.clock.dial = dial;
            }
        }
        y += HIGH + 18.0;
        let clock = &mut self.draft.widgets.clock;
        let half = (w - 24.0) / 2.0;
        let x2 = x + half + 24.0;
        let start = y;
        y += face::letters(ui, x, y, half, &mut clock.face, false);
        y += face::writing(ui, x, y, half, &mut clock.face);
        let mut y2 = start;
        ui.heading("Show", "", x2, y2, half);
        y2 += 30.0;
        ui.switch_row(rect(x2, y2, half, ROW), "\u{E916}", "Seconds", "", &mut clock.shows_seconds);
        y2 += ROW + GAP;
        ui.switch_row(rect(x2, y2, half, ROW), "\u{E787}", "Date", "", &mut clock.shows_date);
        y2 += ROW + 20.0;
        y2 += face::colors(ui, x2, y2, half, &mut clock.face, &mut self.pickers.face, &mut self.is_second_color);
        y.max(y2) - top
    }

    fn draw_weather_widget(&mut self, ui: &mut Ui, x: f32, top: f32, w: f32) -> f32 {
        let look = &mut self.draft.widgets;
        let mut y = top;
        ui.heading("Weather", "Comes from open-meteo.com. It only gets the name of your town.", x, y, w);
        y += 32.0;
        let half = (w - GAP) / 2.0;
        let place = ui.row(rect(x, y, half, ROW), "\u{E707}", "Your town", "", 220.0);
        if let Some(town) = ui.text_box("Town", rect(place.x, place.middle() - 17.0, place.w, 34.0), &look.town, 40) {
            look.town = town;
        }
        let place = ui.row(rect(x + half + GAP, y, half, ROW), "\u{E9CA}", "Degrees", "", 190.0);
        if let Some(i) = ui.choices("Degrees", rect(place.x, place.middle() - 16.0, place.w, 32.0), &["Celsius", "Fahrenheit"], look.is_fahrenheit as usize) {
            look.is_fahrenheit = i == 1;
        }
        y + ROW - top
    }

    fn draw_photo_widget(&mut self, ui: &mut Ui, x: f32, top: f32, w: f32) -> f32 {
        const HIGH: f32 = 62.0;
        const WIDE: f32 = 92.0;
        let mut y = top;
        let photos = &mut self.draft.widgets.photos;
        ui.heading("Photos", if photos.len() > 1 { "A new one every half a minute. Click one here to take it out." } else { "Pick a few, and they take turns" }, x, y, w);
        y += 32.0;
        let columns = ((w + 8.0) / (WIDE + 8.0)) as usize;
        let place = |i: usize| rect(x + (i % columns) as f32 * (WIDE + 8.0), y + (i / columns) as f32 * (HIGH + 8.0), WIDE, HIGH);
        let mut gone = None;
        for (i, path) in photos.iter().enumerate() {
            let area = place(i);
            let me = id("photo").wrapping_add(16 * i as u64);
            let touch = ui.touch(me, area, crate::ui::Pointer::Hand);
            ui.describe(me, crate::ui::Role::Button, &format!("Take out picture {}", i + 1), area, String::new(), false);
            ui.paint.fill(area, 6.0, PLATE);
            let size = (WIDE * 1.4 * ui.paint.scale) as u32;
            if let Some(picture) = ui.paint.keep(("small photo", path, size), || ui.paint.read_picture(&std::fs::read(path).map_err(windows_core::Error::from)?, size)) {
                ui.paint.inside(area, 6.0, 1.0, || ui.paint.cover(&picture, area, 1.0));
            }
            let over = ui.glide(me ^ 2, touch.is_over as u8 as f32, 20.0);
            if over > 0.0 {
                ui.paint.fill(area, 6.0, black(0.55 * over));
                ui.paint.text("\u{E74D}", area, Font::icons(16.0), Align::Center, white(over));
            }
            if touch.is_clicked {
                gone = Some(i);
            }
        }
        let add = place(photos.len());
        if ui.button("Add…", add) {
            ui.wish(Wish::Pick(Pictures::Widget));
        }
        if let Some(i) = gone {
            photos.remove(i);
        }
        add.bottom() - top
    }

    /// How many screens you have, looked up when the window comes to the front
    pub(super) fn count_screens(&mut self) {
        self.screens = system::monitors().len();
    }
}
