//! Mouse cursors.

use super::*;
use crate::extras::cursors::{self, CursorSet, EDGE_WIDTH, Edge, Kind, SIZE, Shape, TILT};

impl MainView {
    pub(super) fn draw_cursors(&mut self, ui: &mut Ui, area: Rect) -> f32 {
        const HIGH: f32 = 112.0;
        const COLUMNS: usize = 5;
        let (x, w, mut y) = (area.x, area.w, area.y);
        let wide = (w - 12.0 * (COLUMNS - 1) as f32) / COLUMNS as f32;
        for (i, (set, name)) in CursorSet::ALL.into_iter().enumerate() {
            let place = rect(x + (i % COLUMNS) as f32 * (wide + 12.0), y + (i / COLUMNS) as f32 * (HIGH + 12.0), wide, HIGH);
            let shown = Cursors { set, ..self.draft.cursors.clone() };
            if ui.card(name, "", place, set == self.draft.cursors.set, |ui, at| {
                plate(ui.paint, at);
                let size = 38.0;
                for (i, kind) in [Kind::Arrow, Kind::Hand].into_iter().enumerate() {
                    let middle = at.x + at.w * (0.33 + 0.36 * i as f32);
                    cursors::draw(ui.paint, rect(middle - size / 2.0, at.middle() - size / 2.0, size, size), &shown, kind, 0.0);
                }
            }) {
                self.draft.cursors.set = set;
            }
        }
        y += 2.0 * HIGH + 12.0 + 20.0;

        let is_on = self.draft.cursors.set != CursorSet::Windows;
        let is_own = self.draft.cursors.set == CursorSet::Own;
        ui.enabled(is_on, |ui| y += self.try_it(ui, rect(x, y, w, 0.0)) + 22.0);

        let mine = &mut self.draft.cursors;
        let half = (w - 24.0) / 2.0;
        let (x2, top) = (x + half + 24.0, y);
        ui.enabled(is_on, |ui| {
            ui.heading("Shape", if is_on { "" } else { "Pick a set first" }, x, y, half);
            y += 30.0;
            const TILE: f32 = 70.0;
            let wide = (half - 24.0) / 4.0;
            for (i, (shape, name)) in Shape::ALL.into_iter().enumerate() {
                let place = rect(x + (i % 4) as f32 * (wide + 8.0), y + (i / 4) as f32 * (TILE + 8.0), wide, TILE);
                let shown = Cursors { shape, tilt: 0.0, drawings: Default::default(), ..mine.clone() };
                if ui.picture_choice(name, place, shape == mine.shape, |ui, at| {
                    ui.paint.fill(at, 7.0, rgb(0x2A303C));
                    let size = 34.0;
                    cursors::draw(ui.paint, rect(at.x + at.w / 2.0 - size * 0.42, at.y + 7.0, size, size), &shown, Kind::Arrow, 0.0);
                }) {
                    mine.shape = shape;
                }
            }
            y += 2.0 * (TILE + 8.0) + 6.0;
            const NAMES: f32 = 62.0;
            ui.named_slider("Size", rect(x, y, half, 24.0), NAMES, &mut mine.size, SIZE, 2.0, whole);
            y += 30.0;
            ui.named_slider("Tilt", rect(x, y, half, 24.0), NAMES, &mut mine.tilt, TILT, 1.0, |v| format!("{v:.0}°"));
            y += 30.0;
            ui.named_slider("Glow", rect(x, y, half, 24.0), NAMES, &mut mine.glow, (0.0, 1.0), 0.05, percent);
            y += 34.0;
            ui.switch_row(rect(x, y, half, ROW), "\u{E7F7}", "Shadow", "A soft one, like in the pictures here", &mut mine.has_shadow);
            y += ROW + GAP;
        });

        let mut y2 = top;
        ui.enabled(is_on, |ui| {
            ui.heading("Edge", "", x2, y2, half);
            y2 += 30.0;
            if let Some(i) = ui.choices("Edge of cursors", rect(x2, y2, half, 32.0), &Edge::ALL.map(|(_, name)| name), mine.edge as usize) {
                mine.edge = Edge::ALL[i].0;
                if mine.edge == Edge::Own {
                    self.cursor_color = 2;
                }
            }
            y2 += 40.0;
            ui.enabled(mine.edge != Edge::None, |ui| _ = ui.named_slider("Width", rect(x2, y2, half, 24.0), 62.0, &mut mine.edge_width, EDGE_WIDTH, 0.1, percent));
            y2 += 40.0;
            let has_edge = mine.edge == Edge::Own;
            if is_own || has_edge {
                ui.heading("Color", "", x2, y2, half);
                y2 += 30.0;
                // Only the colors that do something
                let list: Vec<(usize, &str)> = [(0, "Top"), (1, "Bottom"), (2, "Edge")].into_iter().filter(|(i, _)| if *i == 2 { has_edge } else { is_own }).collect();
                let chosen = list.iter().position(|(i, _)| *i == self.cursor_color).unwrap_or(0);
                if list.len() > 1 {
                    let names: Vec<&str> = list.iter().map(|(_, name)| *name).collect();
                    if let Some(i) = ui.choices("Color of cursors", rect(x2, y2, half, 32.0), &names, chosen) {
                        self.cursor_color = list[i].0;
                    }
                    y2 += 44.0;
                }
                let which = list[chosen].0;
                // One color stays one color until you change the bottom.
                let color = match which {
                    0 => mine.color,
                    1 if mine.has_two => mine.color2,
                    1 => mine.color,
                    _ => mine.edge_color,
                };
                self.pickers.cursors.set(color);
                if let Some(new) = self.pickers.cursors.draw(ui, x2, y2, half) {
                    match which {
                        0 => mine.color = new,
                        1 => (mine.has_two, mine.color2) = (true, new),
                        _ => mine.edge_color = new,
                    }
                }
                y2 += ColorPicker::HEIGHT + 10.0;
                if is_own && mine.has_two {
                    if ui.button("Use one color", rect(x2, y2, ui.button_width("Use one color"), 30.0)) {
                        mine.has_two = false;
                    }
                    y2 += 40.0;
                }
            }
        });
        y = y.max(y2) + 14.0;
        if is_own {
            y += self.draw_designer(ui, x, y, w);
        } else {
            ui.label("Pick \u{201C}Your own\u{201D} to choose the colors, or to draw a cursor yourself.", rect(x, y, w, 20.0), SOFT);
            y += 28.0;
        }
        y - area.y
    }

    /// All of them at their real size, and a place where your mouse looks like the new one.
    fn try_it(&mut self, ui: &mut Ui, area: Rect) -> f32 {
        let mine = &self.draft.cursors;
        let size = mine.size as f32;
        let all = [Kind::Arrow, Kind::Hand, Kind::Text, Kind::Working, Kind::Wait, Kind::Help, Kind::Move, Kind::Sideways, Kind::UpDown, Kind::Falling, Kind::Cross, Kind::No, Kind::Pen, Kind::Up];
        let place = rect(area.x, area.y, area.w, size.max(32.0) + 40.0);
        plate(ui.paint, place);
        let count = (((place.w - 24.0) / (size + 14.0)) as usize).clamp(1, all.len());
        let step = (place.w - 24.0) / count as f32;
        let turn = if ui.is_enabled() && !ui.state.is_calm { ui.turn(1.2) } else { 0.0 };
        for (i, kind) in all.into_iter().take(count).enumerate() {
            let spot = rect(place.x + 12.0 + step * (i as f32 + 0.5) - size / 2.0, place.middle() - size / 2.0, size, size);
            cursors::draw(ui.paint, spot, mine, kind, turn);
        }
        let me = id("try the cursors");
        let touch = ui.touch(me, place, Pointer::None);
        ui.skip_with_tab();
        if touch.is_over {
            let (mx, my) = ui.mouse();
            let at = |kind: Kind| {
                let (px, py) = mine.points_at(kind);
                rect(mx - px * size / 32.0, my - py * size / 32.0, size, size)
            };
            // Over one of them it turns into that one.
            let near = ((mx - place.x - 12.0) / step) as usize;
            let kind = if (near as f32 + 0.5) * step + place.x + 12.0 - mx < size / 2.0 && touch.is_down { all[near.min(count - 1)] } else { Kind::Arrow };
            let spot = at(kind);
            ui.paint.inside(place.inset(-size), 0.0, 1.0, || cursors::draw(ui.paint, spot, mine, kind, turn));
        }
        let words = "Move your mouse over them to try the arrow";
        ui.paint.text(words, rect(area.x, place.bottom() + 6.0, area.w, 18.0), SMALL, Align::Left, SOFT.with(ui.strength()));
        place.h + 24.0
    }
}

/// Half dark and half light, so you see the cursors on both.
pub(super) fn plate(paint: &Painter, area: Rect) {
    paint.inside(area, 6.0, 1.0, || {
        paint.fill(area, 0.0, rgb(0x2A303C));
        paint.fill(rect(area.x + area.w / 2.0, area.y, area.w / 2.0, area.h), 0.0, rgb(0xDDE2EA));
    });
}
