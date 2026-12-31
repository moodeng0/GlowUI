//! What File Explorer can do on top.

use super::*;
use crate::{folders::look::{GLIDE, REACH}, views::window_picture};

impl MainView {
    pub(super) fn draw_explorer(&mut self, ui: &mut Ui, area: Rect) -> f32 {
        const PICTURE: f32 = 222.0;
        let (x, w, mut y) = (area.x, area.w, area.y);
        window_picture::large(ui, &self.wallpaper, rect(x, y, w, PICTURE), &self.draft.windows, self.draft.explorer.folder_sizes);
        y += PICTURE + 18.0;

        let more = &mut self.draft.explorer;
        ui.switch_row(rect(x, y, w, ROW), "\u{E8B7}", "Folder sizes", "Shows how big folders are in the details view, and sorts by it", &mut more.folder_sizes);
        y += ROW + GAP;
        ui.switch_row(rect(x, y, w, ROW), "\u{E8CB}", "Smooth scrolling", "Your mouse wheel glides instead of jumping", &mut more.smooth_scrolling);
        y += ROW + 10.0;
        ui.enabled(more.smooth_scrolling, |ui| {
            let half = (w - 40.0) / 2.0;
            ui.named_slider("Distance", rect(x + 8.0, y, half, 24.0), 70.0, &mut more.reach, REACH, 0.1, percent);
            ui.named_slider("Glide", rect(x + half + 32.0, y, half, 24.0), 50.0, &mut more.glide, GLIDE, 0.05, |v| format!("{v:.2} s"));
        });
        y += 24.0 + 20.0;

        let place = rect(x, y, w, ROW);
        ui.switch_row(place, "\u{EDA2}", "Round disk bars", "In This PC, where you see how full your disks are", &mut more.round_bars);
        // What they'll look like
        let round = ui.glide(id("round bars"), if more.round_bars { 1.0 } else { 0.0 }, 14.0);
        let (wide, high) = (150.0, 13.0 - 4.0 * round);
        let bar = rect(place.right() - 78.0 - wide, place.middle() - high / 2.0, wide, high);
        let color = rgb(0x0F6CBD);
        ui.paint.fill(bar, high / 2.0 * round, white(0.9 - 0.73 * round));
        ui.paint.fill(Rect { w: wide * 0.72, ..bar }, high / 2.0 * round, Ink::across(Rect { w: wide * 0.72, ..bar }, &[(0.0, color), (1.0, crate::views::widget_view::mix(color, white(1.0), 0.28 * round))]));
        y += ROW + 20.0;

        ui.heading("View", "Windows has these too, but hides them well", x, y, w);
        y += 32.0;
        let options = &mut self.draft.options;
        let wide = (w - GAP) / 2.0;
        let rows = [
            ("\u{E8AC}", "File endings", ".txt, .png and so on", &mut options.shows_endings),
            ("\u{E7B3}", "Hidden files", "Shows what Windows hides", &mut options.shows_hidden),
            ("\u{E8FD}", "Compact rows", "More files on your screen", &mut options.is_compact),
            ("\u{E73A}", "Check boxes", "Pick files without the keyboard", &mut options.has_check_boxes),
            ("\u{E7F4}", "Open in This PC", "Instead of Home", &mut options.starts_in_this_pc),
            ("\u{E700}", "Old right-click menu", "Needs a restart of your PC", &mut options.has_old_menu),
        ];
        for (i, (icon, name, words, value)) in rows.into_iter().enumerate() {
            ui.switch_row(rect(x + (i % 2) as f32 * (wide + GAP), y + (i / 2) as f32 * (ROW + GAP), wide, ROW), icon, name, words, value);
        }
        y + 3.0 * (ROW + GAP) - area.y
    }
}
