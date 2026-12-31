//! Makes a whole look out of the colors in your wallpaper.

use super::palette::{Found, apart, deep, is_gray, main_colors, shining};
use crate::{
    folders::look::Glass,
    taskbar::look::{Look, Shape, Style},
    ui::paint::{Color, rgb},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scheme {
    pub name: &'static str,
    pub bar: Look,
    /// What windows are made of, with their color and how strong it is
    pub glass: Glass,
    pub color: Color,
    pub tint: f64,
    /// For everything that glows: cursors, clocks and widgets
    pub accent: (Color, Color),
}

/// Four looks that go with a picture, the closest match first.
pub fn schemes(found: &[Found]) -> Vec<Scheme> {
    let Some((main, second)) = main_colors(found) else { return Vec::new() };
    let is_plain = is_gray(main);
    let (one, two) = if is_plain { (rgb(0xF2F6FC), rgb(0x9FB0C8)) } else { (shining(main), shining(second)) };
    let bar = |style, color, tint, shape| Look { style, color, tint, shape, gap: 6.0, corner: 14.0 };
    // A color for glass that has a bit of light behind it
    let rich = |color: Color| deep(color, if is_plain { 0.35 } else { 0.72 });
    vec![
        Scheme { name: "Match", bar: bar(Style::Blur, rich(main), 0.36, Shape::Floating), glass: Glass::Blur, color: deep(main, 0.24), tint: 0.5, accent: (one, two) },
        Scheme { name: "Contrast", bar: bar(Style::Blur, rich(second), 0.38, Shape::Split), glass: Glass::Blur, color: deep(second, 0.24), tint: 0.52, accent: (two, one) },
        Scheme { name: "Dark", bar: bar(Style::Blur, deep(main, 0.08), 0.58, Shape::Split), glass: Glass::Blur, color: deep(main, 0.07), tint: 0.62, accent: (one, two) },
        Scheme { name: "Clear", bar: bar(Style::Clear, rich(main), 0.1, Shape::Floating), glass: Glass::Clear, color: deep(main, 0.1), tint: 0.42, accent: (one, two) },
    ]
}

/// A few colors to show, without ones that look the same.
pub fn swatches(found: &[Found]) -> Vec<Color> {
    const MOST: usize = 6;
    let mut list: Vec<Color> = Vec::new();
    for f in found {
        let far = |a: Color, b: Color| {
            let one = |a: u8, b: u8| (a as i32 - b as i32).abs();
            one(a.r, b.r) + one(a.g, b.g) + one(a.b, b.b) > 60 || !is_gray(a) && !is_gray(b) && apart(a, b) > 24.0
        };
        if f.share > 0.004 && list.iter().all(|c| far(*c, f.color)) {
            list.push(f.color);
        }
    }
    list.truncate(MOST);
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskbar::look::to_hsv;

    #[test]
    fn a_sunset_gives_warm_glass() {
        let found = [(0x1B1030, 0.5), (0xFF6A3A, 0.3), (0x6A2A8A, 0.2)].map(|(color, share)| Found { color: rgb(color), share });
        let all = schemes(&found);
        assert_eq!(all.len(), 4);
        assert!(apart(all[0].color, rgb(0xFF6A3A)) < 4.0);
        for scheme in &all {
            // White words have to stay easy to read on it.
            assert!(to_hsv(scheme.color).2 <= 0.25, "{scheme:?}");
            assert!(to_hsv(scheme.accent.0).2 > 0.95);
        }
        assert_eq!(swatches(&found).len(), 3);
        assert!(schemes(&[]).is_empty());
    }

    #[test]
    fn a_gray_picture_stays_gray() {
        let found = [Found { color: rgb(0x707274), share: 0.7 }, Found { color: rgb(0x202122), share: 0.3 }];
        assert!(schemes(&found).iter().all(|s| to_hsv(s.color).1 < 0.12 && to_hsv(s.bar.color).1 < 0.12));
    }
}
