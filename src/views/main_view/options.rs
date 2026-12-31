//! How GlowUI itself works. This page doesn't wait for Apply.

use super::*;
use crate::{settings::set_starts_with_windows, updates::Updates};

impl MainView {
    fn save_start(&self) {
        if let Ok(app) = std::env::current_exe() {
            set_starts_with_windows(self.starts, &app);
        }
    }

    pub(super) fn draw_options(&mut self, ui: &mut Ui, area: Rect) -> f32 {
        let shared = self.settings.clone();
        let mut settings = shared.borrow_mut();
        let settings = &mut *settings;
        let before = (settings.use_glass, settings.transparency, settings.ambient_glow);
        let (x, w, mut y) = (area.x, area.w, area.y);
        let mut is_changed = false;
        let row = |y: &mut f32| {
            let place = rect(x, *y, w, ROW);
            *y += ROW + GAP;
            place
        };

        if ui.switch_row(row(&mut y), "\u{E7E8}", "Start with Windows", "So your look is there when you sign in", &mut self.starts) {
            self.save_start();
        }
        ui.enabled(self.starts, |ui| is_changed |= ui.switch_row(row(&mut y), "\u{E890}", "Start hidden", "Only the icon near the clock", &mut settings.start_hidden));
        is_changed |= ui.switch_row(row(&mut y), "\u{E8BB}", "Keep running when closed", "Your look needs GlowUI. If you exit it, everything but your cursors goes back to normal.", &mut settings.keep_running_when_closed);
        let place = ui.row(row(&mut y), "\u{E895}", "New versions", "Automatic waits until this window is closed", 290.0);
        if let Some(i) = ui.choices("New versions", rect(place.x, place.middle() - 16.0, place.w, 32.0), &Updates::NAMES, settings.updates.place()) {
            settings.updates = Updates::ALL[i];
            is_changed = true;
        }

        y += 14.0;
        ui.heading("This window", "", x, y, w);
        y += 30.0;
        let place = ui.row(row(&mut y), "\u{E790}", "Background", "", 190.0);
        if let Some(i) = ui.choices("Background", rect(place.x, place.middle() - 16.0, place.w, 32.0), &["Glass", "Solid"], !settings.use_glass as usize) {
            settings.use_glass = i == 0;
            is_changed = true;
        }
        ui.enabled(settings.use_glass, |ui| {
            let place = ui.row(row(&mut y), "\u{E727}", "Transparency", "", 260.0);
            self.must_save |= ui.named_slider("Transparency", rect(place.x, place.middle() - 12.0, place.w, 24.0), 0.0, &mut settings.transparency, (0.0, 100.0), 1.0, |v| format!("{v:.0}%"));
        });
        is_changed |= ui.switch_row(row(&mut y), "\u{E706}", "Soft light", "In the corners of this window", &mut settings.ambient_glow);

        y += 14.0;
        ui.heading("Backup", "A small file with everything you picked", x, y, w);
        y += 30.0;
        if ui.link_row(row(&mut y), "\u{E74E}", "Save a backup", "To keep, or to use on another PC", None) {
            ui.wish(Wish::SaveBackup);
        }
        if ui.link_row(row(&mut y), "\u{E8E5}", "Open a backup", "You can look at it first. Nothing changes until you click Apply.", None) {
            ui.wish(Wish::OpenBackup);
        }
        if let Some(other) = &self.from_glowbar
            && ui.link_row(row(&mut y), "\u{E90E}", "Use my look from Glowbar", "Its taskbar, clock and pop-ups. You still have to click Apply.", None)
        {
            (self.draft.look, self.draft.corner) = (other.look(), other.corner());
            self.page = Page::Taskbar;
            ui.again();
        }

        if self.tasks.is_given {
            y += 14.0;
            ui.heading("Permission", "", x, y, w);
            y += 30.0;
            ui.enabled(self.tasks.permission != Permission::Asking, |ui| {
                if ui.link_row(row(&mut y), "\u{E9D9}", "Take back the permission for Task Manager", "Windows asks one more time, and then it looks normal again.", None) {
                    settings.windows.task_manager = false;
                    (self.draft.windows.task_manager, self.applied.windows.task_manager) = (false, false);
                    is_changed = true;
                    self.workers.tasks.take_back();
                }
            });
        }

        y += 14.0;
        ui.heading("About", concat!("GlowUI ", env!("CARGO_PKG_VERSION")), x, y, w);
        y += 30.0;
        y += ui.paint.paragraph("Made by Glowware. Free and open source. GlowUI asks github.com if there's a new version, unless you switch that off. It goes online for two more things, and only if you use them: lyrics (lrclib.net gets the name of the song and its artist) and the weather (open-meteo.com gets the name of your town).", rect(x, y, w, 80.0), NORMAL, SOFT) + 16.0;
        let reset = rect(x, y, ui.button_width("Reset this page"), 32.0);
        if ui.button("Reset this page", reset) {
            settings.reset();
            self.starts = false;
            self.save_start();
            is_changed = true;
        }
        let normal = rect(reset.right() + 8.0, y, ui.button_width("Everything back to normal"), 32.0);
        if ui.button("Everything back to normal", normal) {
            self.use_normal();
            self.page = Page::Home;
            ui.again();
        }
        if ui.button("Exit GlowUI", rect(normal.right() + 8.0, y, ui.button_width("Exit GlowUI"), 32.0)) {
            ui.wish(Wish::Quit);
        }
        y += 32.0;

        if is_changed || self.must_save && !ui.state.has_mouse_down() {
            self.must_save = false;
            settings.save();
        }
        if before != (settings.use_glass, settings.transparency, settings.ambient_glow) {
            ui.again();
            ui.wish(Wish::Refresh);
        }
        y - area.y
    }
}
