//! What windows are made of, and see-through windows for other programs.

use super::*;
use crate::{extras::apps::{App, MOST}, views::window_picture};

impl MainView {
    pub(super) fn draw_windows(&mut self, ui: &mut Ui, area: Rect) -> f32 {
        const HIGH: f32 = 164.0;
        let (x, w, mut y) = (area.x, area.w, area.y);
        let wide = (w - 24.0) / 3.0;
        for (i, (glass, name, words)) in Glass::ALL.into_iter().enumerate() {
            let place = rect(x + (i % 3) as f32 * (wide + 12.0), y + (i / 3) as f32 * (HIGH + 12.0), wide, HIGH);
            let look = WindowLook { glass, folders: true, ..self.draft.windows };
            if ui.card(name, words, place, glass == self.draft.windows.glass, |ui, at| window_picture::small(ui, &self.wallpaper, at, &look)) {
                self.draft.windows.glass = glass;
            }
        }
        y += 2.0 * HIGH + 12.0 + 22.0;

        // Which windows on the left, the color on the right
        let look = &mut self.draft.windows;
        let is_on = look.glass != Glass::Normal;
        let half = (w - 24.0) / 2.0;
        let about_tasks = if self.tasks.is_free { "All of its pages" } else { "Asks for permission once" };
        let top = y;
        ui.enabled(is_on, |ui| {
            ui.heading("Use it on", if is_on { "" } else { "Pick a glass first" }, x, y, half);
            y += 30.0;
            for (icon, name, words, value) in [
                ("\u{E8B7}", "File Explorer", "All folder windows", &mut look.folders),
                ("\u{E737}", "Tabs and address bar", "Or keep the top the way it was", &mut look.top_bar),
                ("\u{E770}", "Control Panel", "The old settings", &mut look.control_panel),
                ("\u{E946}", "Small windows", "Properties, copying and so on", &mut look.dialogs),
                ("\u{E713}", "Settings app", "Always a bit blurred", &mut look.settings_app),
                ("\u{E9D9}", "Task Manager", about_tasks, &mut look.task_manager),
            ] {
                ui.switch_row(rect(x, y, half, ROW), icon, name, words, value);
                y += ROW + GAP;
            }
        });
        let (x2, mut y2) = (x + half + 24.0, top);
        let has_color = look.glass.has_color();
        ui.enabled(has_color, |ui| {
            ui.heading("Color", if look.glass == Glass::Mica { "Mica picks its own" } else { "" }, x2, y2, half);
            y2 += 28.0;
            ui.enabled(look.glass != Glass::Solid, |ui| {
                ui.named_slider("Strength", rect(x2, y2, half, 24.0), 66.0, &mut look.tint, (0.0, 1.0), 0.02, percent);
            });
            y2 += 34.0;
            self.pickers.windows.set(look.color);
            if let Some(color) = self.pickers.windows.draw(ui, x2, y2, half) {
                look.color = color;
                // Picking a color should always do something you can see.
                if look.tint < 0.05 {
                    look.tint = 0.5;
                }
            }
            y2 += ColorPicker::HEIGHT;
        });
        y = y.max(y2) + 18.0;
        y += ui.paint.paragraph("The words in windows stay white, so dark colors read best. Glass needs the dark mode of Windows.", rect(x, y, w, 40.0), SMALL, SOFT) + 22.0;

        // Other programs
        ui.heading("Other apps", "The whole window becomes see-through", x, y, w);
        y += 32.0;
        let apps = &mut self.draft.apps;
        ui.switch_row(rect(x, y, w, ROW), "\u{E71D}", "See-through apps", "Pick the ones you want below", &mut apps.is_on);
        y += ROW + 12.0;
        ui.enabled(apps.is_on, |ui| {
            ui.named_slider("See-through", rect(x, y, w, 24.0), 90.0, &mut apps.see_through, (0.02, MOST), 0.02, percent);
            y += 36.0;
            let mut list = self.open_apps.clone();
            list.extend(apps.names.iter().filter(|name| !self.open_apps.iter().any(|a| a.name == **name)).map(|name| App::closed(name)));
            list.sort_by_key(|app| app.title.to_lowercase());
            if list.is_empty() {
                ui.label("Open an app, and it shows up here.", rect(x, y, w, 20.0), SOFT);
                y += 28.0;
            }
            const COLUMNS: usize = 4;
            for (i, app) in list.iter().enumerate() {
                let mut is_on = apps.has(&app.name);
                let at = (x + (i % COLUMNS) as f32 * w / COLUMNS as f32, y + (i / COLUMNS) as f32 * 30.0);
                if ui.check(&app.title, at.0, at.1, &mut is_on) {
                    apps.switch(&app.name);
                }
            }
            y += list.len().div_ceil(COLUMNS) as f32 * 30.0;
        });
        y - area.y
    }
}
