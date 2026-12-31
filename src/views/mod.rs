//! What's in each window.

pub mod bar_picture;
pub mod clock_picture;
pub mod color_picker;
pub mod main_view;
pub mod setup_view;
pub mod song_picture;
pub mod wallpaper;
pub mod widget_view;
pub mod window_picture;

use crate::{
    settings::Settings,
    taskbar::styler::is_supported,
    ui::{Ui, paint::*},
};

/// The logo's colors
pub const SKY: Color = rgb(0x3FC0FF);
pub const DEEP: Color = rgb(0x4B5BFF);
/// The dark layer on top of the glass
pub const DARK: Color = rgb(0x0E1118);

/// The logo, small enough for where it's shown.
pub fn logo(paint: &Painter, area: Rect) {
    let size = (area.w * paint.scale).ceil() as u32;
    if let Some(logo) = paint.keep(("logo", size), || paint.read_picture(include_bytes!("../../assets/logo.png"), size)) {
        paint.picture(&logo, area, 1.0);
    }
}

/// Real blurred glass needs this version of Windows 11. Older ones get the solid look.
pub fn uses_glass(settings: &Settings) -> bool {
    settings.use_glass && is_supported()
}

/// The dark layer on the glass. More transparency makes it thinner.
pub fn dark_layer(ui: &Ui, settings: &Settings) {
    let thickness = if uses_glass(settings) { 0.97 - settings.transparency / 100.0 * 0.52 } else { 1.0 };
    ui.paint.fill(rect(0.0, 0.0, ui.width, ui.height), 0.0, DARK.with(thickness as f32));
}

/// A soft round light.
pub fn light(paint: &Painter, area: Rect, color: Color, strength: f32) {
    paint.oval(
        area,
        Ink::Round {
            stops: vec![(0.0, color.with(strength)), (1.0, color.with(0.0))],
            middle: (area.x + area.w / 2.0, area.y + area.h / 2.0),
            size: (area.w / 2.0, area.h / 2.0),
        },
    );
}

/// A little noise that you can't really see. Without it, soft light shows rings.
pub fn grain(ui: &Ui) {
    const SIZE: u32 = 256;
    let paint = ui.paint;
    let grain = paint.keep("grain", || {
        let mut seed = 0x9E37_79B9u32;
        let pixels: Vec<u8> = (0..SIZE * SIZE)
            .flat_map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                [(seed >> 24) as u8 % 4; 4]
            })
            .collect();
        paint.picture_from(SIZE, SIZE, &pixels)
    });
    let Some(grain) = grain else { return };
    // One of its pixels is one on the screen.
    let size = SIZE as f32 / paint.scale;
    for y in 0..(ui.height / size).ceil() as i32 {
        for x in 0..(ui.width / size).ceil() as i32 {
            paint.sharp_picture(&grain, rect(x as f32 * size, y as f32 * size, size, size));
        }
    }
}
