//! Finds the colors in a picture: your wallpaper, or the cover of a song. Nothing leaves this PC.

use crate::{
    taskbar::look::{from_hsv, to_hsv},
    ui::paint::Color,
};
use std::path::Path;
use windows::{
    Win32::{Graphics::Imaging::*, System::Com::*},
    core::*,
};

/// A color in the picture, and how much of the picture has it, from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    pub color: Color,
    pub share: f64,
}

/// Colors as our eyes see them: how light, and how far to green or red and to blue or yellow. In this kind of numbers
/// two colors that look alike are also close together.
type Seen = [f64; 3];

fn see(r: f64, g: f64, b: f64) -> Seen {
    let line = |c: f64| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
    let (r, g, b) = (line(r), line(g), line(b));
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ]
}

/// The most important colors, the biggest one first. `pixels` are blue, green, red and one more byte each.
pub fn find(pixels: &[u8]) -> Vec<Found> {
    const GROUPS: usize = 8;
    const ROUNDS: usize = 12;
    // First everything that's nearly the same goes together. That makes the rest quick.
    let mut boxes = vec![[0.0f64; 4]; 4096];
    for p in pixels.as_chunks::<4>().0 {
        let place = &mut boxes[(p[2] as usize >> 4) << 8 | (p[1] as usize >> 4) << 4 | p[0] as usize >> 4];
        for (sum, part) in place.iter_mut().zip([p[2] as f64, p[1] as f64, p[0] as f64, 1.0]) {
            *sum += part;
        }
    }
    let points: Vec<(Seen, [f64; 3], f64)> = boxes
        .into_iter()
        .filter(|b| b[3] > 0.0)
        .map(|[r, g, b, count]| ([r, g, b].map(|c| c / count / 255.0), count))
        .map(|(rgb, count)| (see(rgb[0], rgb[1], rgb[2]), rgb, count))
        .collect();
    let all: f64 = points.iter().map(|p| p.2).sum();
    if points.is_empty() {
        return Vec::new();
    }
    let far = |a: &Seen, b: &Seen| a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum::<f64>();
    // Start with the biggest one, and then each time the one that's furthest from the ones we have.
    let biggest = points.iter().max_by(|a, b| a.2.total_cmp(&b.2)).map_or([0.0; 3], |p| p.0);
    let mut centers = vec![biggest];
    while centers.len() < GROUPS.min(points.len()) {
        let distance = |p: &(Seen, [f64; 3], f64)| centers.iter().map(|c| far(c, &p.0)).fold(f64::MAX, f64::min) * p.2.sqrt();
        let Some(next) = points.iter().max_by(|a, b| distance(a).total_cmp(&distance(b))) else { break };
        centers.push(next.0);
    }
    let nearest = |centers: &[Seen], p: &Seen| (0..centers.len()).min_by(|&a, &b| far(&centers[a], p).total_cmp(&far(&centers[b], p))).unwrap_or(0);
    for _ in 0..ROUNDS {
        let mut sums = vec![[0.0; 4]; centers.len()];
        for (seen, _, count) in &points {
            let sum = &mut sums[nearest(&centers, seen)];
            (0..3).for_each(|i| sum[i] += seen[i] * count);
            sum[3] += count;
        }
        for (center, sum) in centers.iter_mut().zip(&sums).filter(|(_, sum)| sum[3] > 0.0) {
            *center = std::array::from_fn(|i| sum[i] / sum[3]);
        }
    }
    let mut sums = vec![[0.0; 4]; centers.len()];
    for (seen, rgb, count) in &points {
        let sum = &mut sums[nearest(&centers, seen)];
        (0..3).for_each(|i| sum[i] += rgb[i] * count);
        sum[3] += count;
    }
    let mut found: Vec<Found> = sums
        .into_iter()
        .filter(|sum| sum[3] > 0.0)
        .map(|sum| {
            let part = |i: usize| (sum[i] / sum[3] * 255.0).round().clamp(0.0, 255.0) as u8;
            Found { color: Color { r: part(0), g: part(1), b: part(2), a: 1.0 }, share: sum[3] / all }
        })
        .collect();
    found.sort_by(|a, b| b.share.total_cmp(&a.share));
    found
}

/// How much a color stands out. A lot of a dull color counts less than a bit of a strong one.
fn weight(found: &Found) -> f64 {
    let (_, strength, brightness) = to_hsv(found.color);
    let vivid = strength * brightness;
    // A few pixels of something bright aren't what the picture is about.
    found.share.max(0.004).powf(0.55) * (0.06 + vivid) * if found.share < 0.01 { 0.4 } else { 1.0 }
}

/// How far two colors are apart on the color wheel, from 0 to 180.
pub fn apart(a: Color, b: Color) -> f64 {
    let turn = (to_hsv(a).0 - to_hsv(b).0).rem_euclid(360.0);
    turn.min(360.0 - turn)
}

/// The color a picture is about, and another one that goes with it.
pub fn main_colors(found: &[Found]) -> Option<(Color, Color)> {
    let main = found.iter().max_by(|a, b| weight(a).total_cmp(&weight(b)))?;
    let other = found
        .iter()
        .filter(|f| to_hsv(f.color).1 > 0.25 && apart(f.color, main.color) > 28.0)
        .max_by(|a, b| weight(a).total_cmp(&weight(b)))
        .map(|f| f.color);
    let (hue, strength, brightness) = to_hsv(main.color);
    // A picture with only one color gets a neighbor on the color wheel.
    Some((main.color, other.unwrap_or_else(|| from_hsv(hue + 32.0, strength, brightness))))
}

/// True for a picture in black, white and gray.
pub fn is_gray(color: Color) -> bool {
    let (_, strength, brightness) = to_hsv(color);
    strength < 0.12 || brightness < 0.06
}

/// The same color, but bright enough to shine on dark glass.
pub fn shining(color: Color) -> Color {
    let (hue, strength, _) = to_hsv(color);
    if is_gray(color) { from_hsv(hue, strength.min(0.1), 1.0) } else { from_hsv(hue, strength.clamp(0.45, 0.78), 1.0) }
}

/// The same color, dark enough for glass with white words on it.
pub fn deep(color: Color, brightness: f64) -> Color {
    let (hue, strength, _) = to_hsv(color);
    from_hsv(hue, if is_gray(color) { strength * 0.5 } else { strength.clamp(0.4, 0.85) }, brightness)
}

pub fn read(path: &Path) -> Result<Vec<u8>> {
    read_bytes(&std::fs::read(path).map_err(|_| Error::empty())?)
}

/// Reads a picture and makes it very small. More isn't needed to find its colors.
pub fn read_bytes(bytes: &[u8]) -> Result<Vec<u8>> {
    const SIZE: u32 = 96;
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let frame = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&frame, SIZE, SIZE, WICBitmapInterpolationModeFant)?;
        let converter = wic.CreateFormatConverter()?;
        converter.Initialize(&scaler, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut pixels = vec![0; (SIZE * SIZE * 4) as usize];
        converter.CopyPixels(std::ptr::null(), SIZE * 4, &mut pixels)?;
        Ok(pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::paint::rgb;

    fn picture(parts: &[(u32, usize)]) -> Vec<u8> {
        parts.iter().flat_map(|&(color, count)| [color as u8, (color >> 8) as u8, (color >> 16) as u8, 255].repeat(count)).collect()
    }

    #[test]
    fn finds_the_colors_that_matter() {
        let found = find(&picture(&[(0x101418, 6000), (0xFF5A2A, 2500), (0x2A6BFF, 900), (0xFFFFFF, 40)]));
        assert_eq!(found[0].color, rgb(0x101418));
        assert!((found[0].share - 6000.0 / 9440.0).abs() < 0.001);
        // Mostly black, but it's about the orange. Blue goes with it.
        assert_eq!(main_colors(&found), Some((rgb(0xFF5A2A), rgb(0x2A6BFF))));
    }

    #[test]
    fn one_color_gets_a_neighbor() {
        let (main, other) = main_colors(&find(&picture(&[(0x2A6BFF, 100)]))).unwrap();
        assert_eq!(main, rgb(0x2A6BFF));
        assert!((apart(main, other) - 32.0).abs() < 1.5);
        assert_eq!(main_colors(&find(&[])), None);
    }

    #[test]
    fn dark_and_bright_ones_keep_their_color() {
        for color in [0xFF5A2A, 0x2A6BFF, 0x118844] {
            assert!(apart(rgb(color), deep(rgb(color), 0.2)) < 3.0 && apart(rgb(color), shining(rgb(color))) < 3.0);
        }
        assert!(is_gray(rgb(0x808488)) && !is_gray(rgb(0x118844)));
    }
}
