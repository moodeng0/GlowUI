//! The weather, with pictures drawn from simple shapes.

use super::*;
use crate::extras::online::{Sky, Weather};

const SUN: [(f32, Color); 2] = [(0.0, rgb(0xFFE27A)), (1.0, rgb(0xFFA726))];
const CLOUD: [(f32, Color); 2] = [(0.0, rgb(0xFFFFFF)), (1.0, rgb(0xC9D6E6))];
const DARK_CLOUD: [(f32, Color); 2] = [(0.0, rgb(0xC3CDDB)), (1.0, rgb(0x8E9CB0))];
const DROP: Color = rgb(0x5CC8FF);

fn degrees(celsius: f64, is_fahrenheit: bool) -> String {
    let value = if is_fahrenheit { celsius * 1.8 + 32.0 } else { celsius };
    // No "-0"
    format!("{:.0}°", value.round() + 0.0)
}

pub(super) fn draw(paint: &Painter, area: Rect, report: &Report, is_fahrenheit: bool) {
    let say = |words: &str, more: &str| {
        sky(paint, rect(area.x + area.w / 2.0 - 24.0, area.y + 26.0, 48.0, 48.0), Sky::FewClouds, true);
        paint.text(words, rect(area.x, area.y + 88.0, area.w, 24.0), Font::semibold(15.0), Align::Center, WORDS);
        paint.text(more, rect(area.x, area.y + 112.0, area.w, 20.0), Font::new(12.5), Align::Center, LESS);
    };
    match report {
        Report::NoTown => say("Where are you?", "Type your town in GlowUI"),
        Report::Asking => say("One moment…", "Looking at the sky"),
        Report::Nothing => say("No weather", "Check the town and your internet"),
        Report::Here(weather) => here(paint, area, weather, is_fahrenheit),
    }
}

fn here(paint: &Painter, area: Rect, weather: &Weather, is_fahrenheit: bool) {
    let inner = area.inset_by(EDGE, 0.0);
    paint.text(&weather.town, rect(inner.x, area.y + 11.0, inner.w - 70.0, 22.0), Font::semibold(15.0), Align::Left, WORDS);
    paint.text(weather.sky.words(), rect(inner.x, area.y + 31.0, inner.w - 70.0, 18.0), Font::new(12.5), Align::Left, LESS);
    let now = degrees(weather.now, is_fahrenheit);
    let font = Font::semibold(42.0);
    paint.text(&now, rect(inner.x - 1.0, area.y + 48.0, inner.w, 50.0), font, Align::Left, WORDS);
    if let Some(today) = weather.days.first() {
        let words = format!("{} to {}", degrees(today.least, is_fahrenheit), degrees(today.most, is_fahrenheit));
        paint.text(&words, rect(inner.x + paint.measure(&now, font).0 + 4.0, area.y + 68.0, 120.0, 20.0), Font::new(12.5), Align::Left, LESS);
    }
    sky(paint, rect(inner.right() - 66.0, area.y + 14.0, 66.0, 66.0), weather.sky, weather.is_day);

    paint.fill(rect(inner.x, area.y + 104.0, inner.w, 1.0), 0.0, white(0.14));
    let names = time::weekdays();
    let step = inner.w / 4.0;
    for (i, day) in weather.days.iter().skip(1).take(4).enumerate() {
        let x = inner.x + i as f32 * step;
        paint.text(&names[day.weekday], rect(x, area.y + 109.0, step, 17.0), Font::new(11.5), Align::Center, LESS);
        sky(paint, rect(x + step / 2.0 - 12.0, area.y + 126.0, 24.0, 24.0), day.sky, true);
        paint.text(&degrees(day.most, is_fahrenheit), rect(x, area.y + 150.0, step, 18.0), Font::semibold(12.5), Align::Center, WORDS);
    }
}

fn sky(paint: &Painter, area: Rect, sky: Sky, is_day: bool) {
    let zoom = area.w / 24.0;
    let at = |x: f32, y: f32| (area.x + x * zoom, area.y + y * zoom);
    let dot = |x: f32, y: f32, size: f32, ink: Ink| {
        let (x, y) = at(x, y);
        paint.dot(x, y, size * zoom, ink);
    };
    let line = |points: &[(f32, f32)], thick: f32, color: Color| {
        let points: Vec<_> = points.iter().map(|&(x, y)| at(x, y)).collect();
        paint.line(&points, thick * zoom, color);
    };
    let sun = |x: f32, y: f32, size: f32| {
        if is_day {
            for i in 0..8 {
                let a = i as f32 / 8.0 * std::f32::consts::TAU;
                let point = |far: f32| (x + a.cos() * size * far, y + a.sin() * size * far);
                line(&[point(0.74), point(0.96)], size * 0.13, SUN[1].1);
            }
            dot(x, y, size, Ink::down(rect(area.x, at(x, y - size / 2.0).1, area.w, size * zoom), &SUN));
        } else {
            moon(paint, at(x, y), size * 1.25 * zoom);
        }
    };
    // All parts share one gradient, so you don't see where they meet.
    let cloud = |x: f32, y: f32, size: f32, stops: &[(f32, Color)]| {
        let all = rect(area.x, at(0.0, y - 5.2 * size).1, area.w, 10.4 * size * zoom);
        let ink = Ink::down(all, stops);
        dot(x - 1.4 * size, y - 1.2 * size, 8.0 * size, ink.clone());
        dot(x + 3.0 * size, y, 6.4 * size, ink.clone());
        let (left, top) = at(x - 7.4 * size, y - 1.2 * size);
        paint.fill(rect(left, top, 14.0 * size * zoom, 5.0 * size * zoom), 2.5 * size * zoom, ink);
    };
    match sky {
        Sky::Clear => sun(12.0, 12.0, 11.5),
        Sky::FewClouds => {
            sun(8.6, 8.8, 8.2);
            cloud(13.8, 15.2, 1.12, &CLOUD);
        }
        Sky::Clouds => {
            cloud(15.4, 9.6, 0.9, &DARK_CLOUD);
            cloud(11.6, 14.6, 1.25, &CLOUD);
        }
        Sky::Fog => {
            cloud(12.4, 9.4, 1.2, &CLOUD);
            for (y, from, to) in [(16.6, 5.0, 19.0), (19.4, 7.5, 21.0), (22.2, 4.0, 15.5)] {
                line(&[(from, y), (to, y)], 1.4, white(0.75));
            }
        }
        Sky::Rain => {
            cloud(12.4, 9.8, 1.25, &DARK_CLOUD);
            for (x, y) in [(7.6, 17.0), (12.2, 18.6), (16.8, 17.0)] {
                line(&[(x, y), (x - 1.3, y + 3.6)], 1.6, DROP);
            }
        }
        Sky::Snow => {
            cloud(12.4, 9.8, 1.25, &CLOUD);
            for (x, y) in [(7.4, 18.0), (12.4, 20.8), (17.2, 18.0)] {
                dot(x, y, 2.5, white(1.0).into());
            }
        }
        Sky::Storm => {
            cloud(12.4, 9.4, 1.25, &DARK_CLOUD);
            line(&[(13.4, 14.6), (10.6, 18.6), (13.8, 18.6), (11.0, 22.8)], 1.8, rgb(0xFFD24A));
        }
    }
}

/// A circle with a bite out of it
fn moon(paint: &Painter, (x, y): (f32, f32), size: f32) {
    let far = size / 2.0;
    // Two arcs from one tip to the other. The inner one comes from a circle that's moved to the side.
    let count = 24;
    let point = |turn: f32, r: f32, cx: f32, cy: f32| (cx + turn.cos() * r, cy + turn.sin() * r);
    let (cx, cy, r) = (x + far * 0.42, y - far * 0.3, far * 0.8);
    for i in 0..count {
        // Thin slices, from the outer edge to the inner one
        let a = 0.35 + i as f32 / count as f32 * 4.0;
        let outer = point(a, far * 0.92, x, y);
        let (dx, dy) = (outer.0 - cx, outer.1 - cy);
        let length = (dx * dx + dy * dy).sqrt().max(0.01);
        if length > r {
            let inner = (cx + dx / length * r, cy + dy / length * r);
            paint.line(&[outer, inner], far * 0.2, rgb(0xFFE9B8));
        }
    }
}
