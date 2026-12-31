//! The pages for the taskbar, its clock and its pop-ups. All three have the same big picture.

use super::*;
use crate::{
    taskbar::{
        look::{CORNER, ClockStyle, GAP as GAPS, POPUP_CORNER, PopupEdge, QUICK_THEMES, READY, Shape, Slider, TileOff, TileShape, TimeColor},
        place::Edge,
    },
    views::bar_picture,
};

/// Between the picture and the right side
const BETWEEN: f32 = 26.0;

impl MainView {
    /// The big picture. Returns the place that's left below it.
    fn draw_bar_picture(&mut self, ui: &mut Ui, area: Rect, below: f32) -> Rect {
        let picture = rect(area.x, area.y, area.w - RIGHT_SIDE - BETWEEN, area.h - below - 20.0);
        ui.paint.shadow(picture, 12.0);
        self.picture.shows_popup = self.page == Page::Popups;
        self.picture.draw(ui, &self.wallpaper, picture, &self.draft.look, self.draft.place, &self.draft.corner);
        rect(area.x, picture.bottom() + 16.0, picture.w, below - 16.0)
    }

    fn draw_right(&mut self, ui: &mut Ui, area: Rect, draw: impl FnOnce(&mut Self, &mut Ui, Rect) -> f32) {
        let view = rect(area.right() - RIGHT_SIDE, area.y, RIGHT_SIDE, area.h);
        let mut scroll = self.scroll;
        ui.scrolled(view, &mut scroll, |ui, area| draw(self, ui, area) + 16.0);
        self.scroll = scroll;
    }

    pub(super) fn draw_taskbar(&mut self, ui: &mut Ui, area: Rect) {
        const LOOK_HEIGHT: f32 = 64.0;
        let below = self.draw_bar_picture(ui, area, 16.0 + 32.0 + 18.0 + 30.0 + 2.0 * LOOK_HEIGHT + 10.0);

        // Position
        let words = Edge::ALL.map(|(_, name)| name);
        let row = rect(below.x, below.y, ui.choices_width(&words), 32.0);
        if let Some(i) = ui.choices("Position", row, &words, self.draft.place.edge as usize) {
            self.draft.place.edge = Edge::ALL[i].0;
            self.could_not_move = false;
        }
        let words = [if self.draft.place.edge.is_upright() { "Top" } else { "Left" }, "Center"];
        let row = rect(below.right() - ui.choices_width(&words), below.y, ui.choices_width(&words), 32.0);
        let (wide, _) = ui.paint.measure("Icons", NORMAL);
        ui.label("Icons", rect(row.x - wide - 11.0, below.y, wide + 2.0, 32.0), TEXT);
        if let Some(i) = ui.choices("Icons", row, &words, self.draft.place.is_centered as usize) {
            self.draft.place.is_centered = i == 1;
            self.could_not_move = false;
        }

        // Finished looks
        let y = below.y + 50.0;
        ui.heading("Looks", "A finished look in one click", below.x, y, below.w);
        let wide = (below.w - 20.0) / 3.0;
        for (i, (name, look)) in READY.iter().enumerate() {
            let place = rect(below.x + (i % 3) as f32 * (wide + 10.0), y + 30.0 + (i / 3) as f32 * (LOOK_HEIGHT + 10.0), wide, LOOK_HEIGHT);
            if ui.picture_choice(name, place, look.looks_like(&self.draft.look), |ui, at| bar_picture::small_and_kept(ui, &self.wallpaper, at, name, look)) {
                self.draft.look = *look;
            }
        }
        self.draw_right(ui, area, Self::draw_glass);
    }

    // Picking a color or shape should always do something you can see.
    fn use_a_style(&mut self) {
        if self.draft.look.style == Style::Normal {
            self.draft.look.style = Style::Blur;
        }
    }

    fn set_color(&mut self, color: Color) {
        self.use_a_style();
        let look = &mut self.draft.look;
        look.color = color;
        if look.style != Style::Solid && look.tint < 0.05 {
            look.tint = 0.3;
        }
    }

    fn draw_glass(&mut self, ui: &mut Ui, area: Rect) -> f32 {
        const NAMES: f32 = 62.0;
        let (x, w, mut y) = (area.x, area.w, area.y);
        ui.heading("Style", "", x, y, w);
        y += 29.0;
        let wide = (w - 30.0) / 4.0;
        for (i, (style, name)) in Style::ALL.into_iter().enumerate() {
            let look = Look { style, shape: if self.draft.look.shape == Shape::Split { Shape::Floating } else { self.draft.look.shape }, ..self.draft.look };
            let place = rect(x + i as f32 * (wide + 10.0), y, wide, 64.0);
            if ui.picture_choice(name, place, style == self.draft.look.style, |ui, at| bar_picture::small(ui, &self.wallpaper, at, &look)) {
                self.draft.look.style = style;
            }
        }

        y += 64.0 + 16.0;
        ui.heading("Shape", "", x, y, w);
        y += 30.0;
        let shapes = [Shape::Full, Shape::Floating, Shape::Split];
        let floats = self.draft.look.floats();
        let chosen = if floats { self.draft.look.shape as usize } else { 0 };
        if let Some(i) = ui.choices("Shape", rect(x, y, w, 32.0), &["Full width", "Floating", "Split"], chosen) {
            self.use_a_style();
            self.draft.look.shape = shapes[i];
        }
        y += 42.0;
        ui.enabled(floats, |ui| {
            let look = &mut self.draft.look;
            ui.named_slider("Corners", rect(x, y, w, 24.0), NAMES, &mut look.corner, CORNER, 1.0, whole);
            ui.named_slider("Gap", rect(x, y + 30.0, w, 24.0), NAMES, &mut look.gap, GAPS, 1.0, whole);
        });

        y += 54.0 + 16.0;
        let uses_tint = matches!(self.draft.look.style, Style::Clear | Style::Blur);
        ui.heading("Color", if uses_tint && self.draft.look.tint < 0.005 { "Move Tint to see it" } else { "" }, x, y, w);
        y += 28.0;
        ui.enabled(uses_tint, |ui| _ = ui.named_slider("Tint", rect(x, y, w, 24.0), NAMES, &mut self.draft.look.tint, (0.0, 1.0), 0.02, percent));
        y += 34.0;
        self.pickers.taskbar.set(self.draft.look.color);
        if let Some(color) = self.pickers.taskbar.draw(ui, x, y, w) {
            self.set_color(color);
        }
        y + ColorPicker::HEIGHT - area.y
    }

    pub(super) fn draw_clock(&mut self, ui: &mut Ui, area: Rect) {
        const HIGH: f32 = 72.0;
        let below = self.draw_bar_picture(ui, area, 16.0 + HIGH);
        let wide = (below.w - 30.0) / 4.0;
        for (i, (clock, name)) in ClockStyle::ALL.into_iter().enumerate() {
            let place = rect(below.x + i as f32 * (wide + 10.0), below.y, wide, HIGH);
            let corner = Corner { clock, ..self.draft.corner };
            let look = self.draft.look;
            if ui.picture_choice(name, place, clock == self.draft.corner.clock, |ui, at| bar_picture::small_clock(ui, &self.wallpaper, at, &look, &corner)) {
                self.draft.corner.clock = clock;
            }
        }
        self.draw_right(ui, area, |me, ui, area| {
            let corner = &mut me.draft.corner;
            let (x, w, mut y) = (area.x, area.w, area.y);
            let mut row = |ui: &mut Ui, icon: &str, name: &str, words: &str, is_on: &mut bool| {
                ui.switch_row(rect(x, y, w, ROW), icon, name, words, is_on);
                y += ROW + GAP;
            };
            row(ui, "\u{E787}", "Show the date", "", &mut corner.shows_date);
            row(ui, "\u{E916}", "Show seconds", "", &mut corner.shows_seconds);
            y += 14.0;
            y += face::letters(ui, x, y, w, &mut corner.face, true);
            y += face::colors(ui, x, y, w, &mut corner.face, &mut me.pickers.face, &mut me.is_second_color);
            y += face::writing(ui, x, y, w, &mut corner.face);
            ui.heading("Next to it", "", x, y, w);
            y += 30.0;
            let mut row = |ui: &mut Ui, icon: &str, name: &str, words: &str, is_on: &mut bool| {
                ui.switch_row(rect(x, y, w, ROW), icon, name, words, is_on);
                y += ROW + GAP;
            };
            row(ui, "\u{E70E}", "Hide the arrow", "Then open GlowUI from Start", &mut corner.hides_arrow);
            row(ui, "\u{F2B7}", "Hide the language", "", &mut corner.hides_language);
            y - area.y
        });
    }

    pub(super) fn draw_popups(&mut self, ui: &mut Ui, area: Rect) {
        const HIGH: f32 = 72.0;
        let rows = ui.glide(id("rows of pop-ups"), if self.is_for_quick { 2.0 } else { 1.0 }, 16.0);
        let below = self.draw_bar_picture(ui, area, 16.0 + HIGH + (rows - 1.0) * (HIGH + 8.0));
        let look = self.draft.look;
        let wide = (below.w - 30.0) / 4.0;
        if self.is_for_quick {
            for (i, (name, theme)) in QUICK_THEMES.iter().enumerate() {
                let place = rect(below.x + (i % 4) as f32 * (wide + 10.0), below.y + (i / 4) as f32 * (HIGH + 8.0), wide, HIGH);
                let popups = self.draft.corner.popups;
                if ui.picture_choice(name, place, theme.looks_like(&self.draft.corner.quick), |ui, at| bar_picture::small_quick(ui, &self.wallpaper, at, &popups, &look, theme)) {
                    self.draft.corner.quick = *theme;
                }
            }
            return self.draw_right(ui, area, Self::draw_quick_options);
        }
        for (i, (style, name)) in Style::ALL.into_iter().enumerate() {
            let shown = Popups { style, ..self.draft.corner.popups };
            let place = rect(below.x + i as f32 * (wide + 10.0), below.y, wide, HIGH);
            if ui.picture_choice(name, place, style == shown.style && style == self.draft.corner.popups.style, |ui, at| {
                bar_picture::small_popup(ui, &self.wallpaper, at, &shown, &look)
            }) {
                self.draft.corner.popups.style = style;
            }
        }
        self.draw_right(ui, area, Self::draw_popup_options);
    }

    /// The glass of all pop-ups, or what's in quick settings
    fn draw_popup_parts(&mut self, ui: &mut Ui, area: Rect) -> f32 {
        if let Some(i) = ui.choices("Change", rect(area.x, area.y, area.w, 34.0), &["All pop-ups", "Quick settings"], self.is_for_quick as usize) {
            self.is_for_quick = i == 1;
        }
        34.0 + 16.0
    }

    fn draw_quick_options(&mut self, ui: &mut Ui, area: Rect) -> f32 {
        let (x, w, mut y) = (area.x, area.w, area.y);
        y += self.draw_popup_parts(ui, area);
        let quick = &mut self.draft.corner.quick;
        ui.heading("Buttons", "", x, y, w);
        y += 30.0;
        if let Some(i) = ui.choices("Shape of buttons", rect(x, y, w, 32.0), &TileShape::ALL.map(|(_, name)| name), quick.shape as usize) {
            quick.shape = TileShape::ALL[i].0;
        }
        y += 32.0 + 16.0;
        ui.heading("When they're off", "", x, y, w);
        y += 30.0;
        if let Some(i) = ui.choices("Buttons that are off", rect(x, y, w, 32.0), &TileOff::ALL.map(|(_, name)| name), quick.off as usize) {
            quick.off = TileOff::ALL[i].0;
        }
        y += 32.0 + 16.0;
        ui.heading("Volume bar", "", x, y, w);
        y += 30.0;
        if let Some(i) = ui.choices("Volume bar", rect(x, y, w, 32.0), &Slider::ALL.map(|(_, name)| name), quick.slider as usize) {
            quick.slider = Slider::ALL[i].0;
        }
        y += 32.0 + 16.0;
        ui.heading("Color", "", x, y, w);
        y += 30.0;
        if let Some(i) = ui.choices("Color of buttons", rect(x, y, w, 32.0), &TimeColor::ALL.map(|(_, name)| name), quick.colors as usize) {
            quick.colors = TimeColor::ALL[i].0;
        }
        y += 32.0 + 10.0;
        if quick.colors == TimeColor::Two {
            if let Some(i) = ui.choices("Which color", rect(x, y, w, 30.0), &["Left", "Right"], self.is_second_color as usize) {
                self.is_second_color = i == 1;
            }
            y += 30.0 + 12.0;
        }
        if matches!(quick.colors, TimeColor::Own | TimeColor::Two) {
            let color = if quick.colors == TimeColor::Two && self.is_second_color { &mut quick.color2 } else { &mut quick.color };
            self.pickers.quick.set(*color);
            if let Some(new) = self.pickers.quick.draw(ui, x, y, w) {
                *color = new;
            }
            y += ColorPicker::HEIGHT + 14.0;
        }
        y - area.y
    }

    fn draw_popup_options(&mut self, ui: &mut Ui, area: Rect) -> f32 {
        const NAMES: f32 = 84.0;
        let (x, w, mut y) = (area.x, area.w, area.y);
        y += self.draw_popup_parts(ui, area);
        let popups = &mut self.draft.corner.popups;
        let is_on = popups.style != Style::Normal;
        ui.enabled(is_on, |ui| {
            ui.heading("Use it on", if is_on { "" } else { "Pick a style first" }, x, y, w);
            y += 31.0;
            let second = x + (w - 10.0) / 2.0 + 10.0;
            ui.check("Start menu", x, y, &mut popups.start);
            ui.check("Quick settings", second, y, &mut popups.quick_settings);
            y += 28.0;
            ui.check("Notifications", x, y, &mut popups.notifications);
            ui.check("Hidden icons", second, y, &mut popups.hidden_icons);
            y += 20.0 + 16.0;

            ui.heading("Edge", "", x, y, w);
            y += 30.0;
            let chosen = PopupEdge::ALL.iter().position(|(edge, _)| *edge == popups.edge).unwrap_or(0);
            if let Some(i) = ui.choices("Edge", rect(x, y, w, 32.0), &PopupEdge::ALL.map(|(_, name)| name), chosen) {
                popups.edge = PopupEdge::ALL[i].0;
            }
            y += 32.0 + 8.0;
        });
        ui.enabled(is_on && popups.edge.glows(), |ui| _ = ui.named_slider("Glow", rect(x, y, w, 24.0), NAMES, &mut popups.glow, (0.0, 1.0), 0.02, percent));
        y += 28.0;
        ui.enabled(is_on, |ui| {
            ui.named_slider("Roundness", rect(x, y, w, 24.0), NAMES, &mut popups.corner, POPUP_CORNER, 1.0, whole);
            y += 24.0 + 16.0;

            ui.heading("Color", "", x, y, w);
            y += 30.0;
            if let Some(i) = ui.choices("Color", rect(x, y, w, 32.0), &["Same as taskbar", "Its own"], popups.has_own_color as usize) {
                popups.has_own_color = i == 1;
            }
            y += 32.0 + 8.0;
            ui.named_slider("Strength", rect(x, y, w, 24.0), NAMES, &mut popups.tint, (0.0, 1.0), 0.02, percent);
            y += 28.0;
        });
        ui.enabled(is_on && popups.style != Style::Solid, |ui| {
            ui.named_slider("See-through", rect(x, y, w, 24.0), NAMES, &mut popups.see_through, (0.0, 1.0), 0.02, percent);
        });
        y += 24.0 + 14.0;
        if popups.has_own_color {
            self.pickers.popups.set(popups.color);
            ui.enabled(is_on, |ui| {
                if let Some(color) = self.pickers.popups.draw(ui, x, y, w) {
                    popups.color = color;
                    // Picking a color should always do something you can see.
                    if popups.tint < 0.05 {
                        popups.tint = 0.3;
                    }
                }
            });
            y += ColorPicker::HEIGHT;
        }
        y - area.y
    }
}
