//! How your PC is doing: its processor, disks and internet.

use super::*;
use crate::extras::widgets::{self, Disk, MOST_DISKS, Meter, Traffic, speed_words};
use std::{collections::VecDeque, time::Instant};

const HOT: Color = rgb(0xFF7A66);

/// True once every so many milliseconds
fn is_time(before: &mut Option<Instant>, every: u128) -> bool {
    let is_time = before.is_none_or(|at| at.elapsed().as_millis() > every);
    if is_time {
        *before = Some(Instant::now());
    }
    is_time
}

#[derive(Default)]
pub(super) struct Computer {
    meter: Meter,
    parts: [f64; 3],
    read_at: Option<Instant>,
}

impl Computer {
    pub(super) fn draw(&mut self, ui: &mut Ui, area: Rect, shine: Shine) {
        // The processor's number is about the time since the last look, so not too often.
        if is_time(&mut self.read_at, 900) {
            let load = self.meter.read();
            self.parts = [load.processor, load.memory, load.disk];
        }
        let mut i = 0;
        let parts = self.parts.map(|part| {
            i += 1;
            ui.glide(id("load") ^ (i << 8), part as f32, 6.0)
        });
        computer(ui.paint, area, parts, shine);
    }
}

pub(super) fn computer(paint: &Painter, area: Rect, parts: [f32; 3], shine: Shine) {
    heading(paint, area, "This PC", "");
    let step = (area.w - 2.0 * EDGE) / 3.0;
    for (i, (name, part)) in ["Processor", "Memory", "Disk"].into_iter().zip(parts).enumerate() {
        let (x, y, size) = (area.x + EDGE + (i as f32 + 0.5) * step, area.y + 74.0, 54.0);
        paint.ring(x, y, size, 5.0, EMPTY);
        let place = rect(x - size / 2.0, y - size / 2.0, size, size);
        arc(paint, (x, y), size, 5.0, part.clamp(0.002, 1.0), if part > 0.9 { HOT.into() } else { shine.down(place) });
        paint.text(&format!("{:.0}%", part * 100.0), place, Font::semibold(13.0), Align::Center, WORDS);
        paint.text(name, rect(x - step / 2.0, area.y + 106.0, step, 20.0), Font::new(12.0), Align::Center, LESS);
    }
}

// ---- Internet ----

const MOMENTS: usize = 40;

#[derive(Default)]
pub(super) struct Speed {
    traffic: Traffic,
    /// In and out, with the last second at the end
    past: VecDeque<(f64, f64)>,
    read_at: Option<Instant>,
    /// The highest one in the picture. It changes slowly, so the bars don't jump.
    top: f32,
}

impl Speed {
    pub(super) fn draw(&mut self, ui: &mut Ui, area: Rect, shine: Shine) {
        if is_time(&mut self.read_at, 900) {
            // The first time there's nothing to compare with.
            let is_first = self.past.is_empty();
            let now = self.traffic.read();
            self.past.push_back(if is_first { (0.0, 0.0) } else { now });
            if self.past.len() > MOMENTS {
                self.past.pop_front();
            }
        }
        let top = ui.glide(id("top speed"), highest(&self.past), 5.0);
        self.top = top;
        speed(ui.paint, area, self.past.make_contiguous(), self.top, shine);
    }
}

fn highest(past: &VecDeque<(f64, f64)>) -> f32 {
    /// With nothing going on, a few bytes shouldn't look like a lot.
    const LEAST: f64 = 60_000.0;
    past.iter().map(|(a, b)| a.max(*b)).fold(LEAST, f64::max) as f32
}

fn speed(paint: &Painter, area: Rect, past: &[(f64, f64)], top: f32, shine: Shine) {
    heading(paint, area, "Internet", "");
    let (got, sent) = past.last().copied().unwrap_or_default();
    let half = (area.w - 2.0 * EDGE) / 2.0;
    for (i, (icon, bytes, color)) in [("\u{E74B}", got, shine.0), ("\u{E74A}", sent, shine.1)].into_iter().enumerate() {
        let x = area.x + EDGE + i as f32 * half;
        paint.text(icon, rect(x, area.y + 36.0, 14.0, 28.0), Font::icons(11.0), Align::Left, mix(color, white(1.0), 0.25));
        let (words, unit) = speed_words(bytes);
        let font = Font::semibold(20.0);
        paint.text(&words, rect(x + 18.0, area.y + 36.0, half, 28.0), font, Align::Left, WORDS);
        let wide = paint.measure(&words, font).0;
        paint.text(unit, rect(x + 22.0 + wide, area.y + 39.0, half, 24.0), Font::new(11.5), Align::Left, LESS);
    }
    // What came in goes up from the line, what went out goes down.
    let graph = rect(area.x + EDGE, area.y + 72.0, area.w - 2.0 * EDGE, area.h - 72.0 - 14.0);
    let line = graph.y + graph.h * 0.7;
    let step = graph.w / MOMENTS as f32;
    for i in 0..MOMENTS {
        let x = graph.x + i as f32 * step;
        let moment = (past.len() + i).checked_sub(MOMENTS).and_then(|i| past.get(i)).copied().unwrap_or_default();
        // Small numbers would be invisible next to a big one, so this isn't quite in proportion.
        let tall = |bytes: f64, room: f32| ((bytes as f32 / top.max(1.0)).clamp(0.0, 1.0).powf(0.6) * room).max(1.0);
        let (up, down) = (tall(moment.0, graph.h * 0.7 - 1.0), tall(moment.1, graph.h * 0.3 - 1.0));
        let fade = 0.35 + 0.65 * i as f32 / MOMENTS as f32;
        paint.fill(rect(x, line - 1.0 - up, step - 1.6, up), 1.0, shine.0.with(fade));
        paint.fill(rect(x, line + 1.0, step - 1.6, down), 1.0, shine.1.with(fade));
    }
}

pub(super) fn speed_sample(paint: &Painter, area: Rect, shine: Shine) {
    let past: Vec<(f64, f64)> = (0..MOMENTS as i32).map(|i| (i as f64 * 0.45).sin().abs() + (i as f64 * 0.17).cos().abs()).map(|v| (v * 1.2e6, 1.4e5 + v * 1.1e5)).collect();
    speed(paint, area, &past, 2.4e6, shine);
}

// ---- Disks ----

#[derive(Default)]
pub(super) struct Disks {
    all: Vec<Disk>,
    read_at: Option<Instant>,
}

impl Disks {
    pub(super) fn draw(&mut self, ui: &mut Ui, area: Rect, shine: Shine) {
        if is_time(&mut self.read_at, 10_000) {
            self.all = widgets::disks();
        }
        disks(ui.paint, area, &self.all, shine);
    }
}

pub(super) fn disks(paint: &Painter, area: Rect, all: &[Disk], shine: Shine) {
    heading(paint, area, "Disks", "");
    for (i, disk) in all.iter().take(MOST_DISKS).enumerate() {
        let row = rect(area.x + EDGE, area.y + 40.0 + i as f32 * 42.0, area.w - 2.0 * EDGE, 36.0);
        let name = if disk.name.is_empty() { format!("{}:", disk.letter) } else { format!("{} ({}:)", disk.name, disk.letter) };
        let free = match disk.free as f64 / 1024f64.powi(3) {
            gb if gb >= 1000.0 => format!("{:.1} TB free", gb / 1024.0),
            gb if gb >= 10.0 => format!("{gb:.0} GB free"),
            gb => format!("{gb:.1} GB free"),
        };
        let words = rect(row.x, row.y, row.w, 20.0);
        let used = paint.measure(&free, Font::new(12.0)).0;
        paint.text(&name, rect(words.x, words.y, words.w - used - 10.0, words.h), Font::new(13.0), Align::Left, WORDS);
        paint.text(&free, words, Font::new(12.0), Align::Right, LESS);
        let bar = rect(row.x, row.y + 24.0, row.w, 7.0);
        paint.fill(bar, 3.5, EMPTY);
        let full = rect(bar.x, bar.y, (bar.w * disk.used as f32).max(7.0), bar.h);
        paint.fill(full, 3.5, if disk.used > 0.92 { HOT.into() } else { shine.across(bar) });
    }
}
