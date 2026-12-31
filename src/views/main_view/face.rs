//! Everything about the letters on a clock. The one on the taskbar and the widget both use this.

use super::*;
use crate::{
    system::time,
    taskbar::{look::{FACE_SIZE, Face, TimeColor}, notes},
    views::clock_picture::{face_font, time_ink},
};

/// Draws all the choices. Returns how tall they are.
pub(super) fn letters(ui: &mut Ui, x: f32, top: f32, w: f32, face: &mut Face, has_size: bool) -> f32 {
    const NAMES: f32 = 56.0;
    let mut y = top;
    ui.heading("Letters", "", x, y, w);
    y += 30.0;
    const COLUMNS: usize = 4;
    const HIGH: f32 = 62.0;
    let wide = (w - 8.0 * (COLUMNS - 1) as f32) / COLUMNS as f32;
    let sample = time::on(&face.note(), false, false);
    for (i, (name, _)) in notes::FONTS.iter().enumerate() {
        let place = rect(x + (i % COLUMNS) as f32 * (wide + 8.0), y + (i / COLUMNS) as f32 * (HIGH + 8.0), wide, HIGH);
        let shown = Face { font: i, size: 1.0, ..*face };
        if ui.picture_choice(name, place, i == face.font, |ui, at| {
            ui.paint.fill(at, 7.0, black(0.28));
            let note = shown.note();
            let font = ui.paint.fitted(&sample, face_font(&note, 18.0, note.weight(600) as i32), at.w - 10.0);
            let words = rect(at.x, at.y + 3.0, at.w, at.h - 23.0);
            let used = ui.paint.measure(&sample, font).0;
            ui.paint.text(&sample, words, font, Align::Center, time_ink(&shown, rect(at.x + (at.w - used) / 2.0, words.y, used, words.h), 1.0, white(1.0)));
        }) {
            face.font = i;
        }
    }
    y += 2.0 * (HIGH + 8.0) + 4.0;
    if let Some(i) = ui.choices("How bold", rect(x, y, w, 32.0), &notes::WEIGHTS.map(|(name, _)| name), face.weight.min(notes::WEIGHTS.len() - 1)) {
        face.weight = i;
    }
    y += 32.0 + 10.0;
    if has_size {
        ui.named_slider("Size", rect(x, y, w, 24.0), NAMES, &mut face.size, FACE_SIZE, 0.05, percent);
        y += 24.0 + 10.0;
    }
    y + 8.0 - top
}

pub(super) fn colors(ui: &mut Ui, x: f32, top: f32, w: f32, face: &mut Face, picker: &mut ColorPicker, is_second: &mut bool) -> f32 {
    let mut y = top;
    ui.heading("Color", "", x, y, w);
    y += 30.0;
    if let Some(i) = ui.choices("Color of the time", rect(x, y, w, 32.0), &TimeColor::ALL.map(|(_, name)| name), face.colors as usize) {
        face.colors = TimeColor::ALL[i].0;
    }
    y += 32.0 + 10.0;
    if face.colors == TimeColor::Two {
        if let Some(i) = ui.choices("Which color", rect(x, y, w, 30.0), &["Left", "Right"], *is_second as usize) {
            *is_second = i == 1;
        }
        y += 30.0 + 12.0;
    }
    if matches!(face.colors, TimeColor::Own | TimeColor::Two) {
        let color = if face.colors == TimeColor::Two && *is_second { &mut face.color2 } else { &mut face.color };
        picker.set(*color);
        if let Some(new) = picker.draw(ui, x, y, w) {
            *color = new;
        }
        y += ColorPicker::HEIGHT + 14.0;
    }
    ui.enabled(face.colors != TimeColor::Usual, |ui| _ = ui.switch_row(rect(x, y, w, ROW), "\u{E787}", "Color the date too", "", &mut face.colors_date));
    y + ROW + 14.0 - top
}

pub(super) fn writing(ui: &mut Ui, x: f32, top: f32, w: f32, face: &mut Face) -> f32 {
    let mut y = top;
    ui.heading("Time and date", "", x, y, w);
    y += 30.0;
    let chosen = [0, 12, 24].iter().position(|h| *h == face.hours).unwrap_or(0);
    if let Some(i) = ui.choices("Hours", rect(x, y, w, 32.0), &["Like Windows", "12 hours", "24 hours"], chosen) {
        face.hours = [0, 12, 24][i];
    }
    y += 32.0 + 10.0;
    let mut dates = vec!["Usual".to_string()];
    dates.extend(notes::DATES.iter().map(|format| time::date(format)));
    let (picked, high) = tiles(ui, "Date", &dates, face.date, rect(x, y, w, 0.0), 2);
    if let Some(i) = picked {
        face.date = i;
    }
    y + high + 14.0 - top
}
