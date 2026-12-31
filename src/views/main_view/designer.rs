//! Draw your own cursors, square by square.

use super::*;
use crate::{
    app::Pictures,
    extras::cursors::{self, Drawing, Drawn},
    ui::Key,
};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Pencil,
    Eraser,
    Fill,
    /// Takes a color from the drawing
    Pick,
    /// The square the cursor points with
    Point,
}

const TOOLS: [(Tool, &str, &str); 5] = [
    (Tool::Pencil, "Pencil", "\u{E70F}"),
    (Tool::Eraser, "Eraser", "\u{E75C}"),
    (Tool::Fill, "Fill", "\u{E771}"),
    (Tool::Pick, "Pick a color", "\u{EF3C}"),
    (Tool::Point, "Where it points", "\u{E7C9}"),
];

type Step = (Drawn, Option<Drawing>);

pub(super) struct Designer {
    which: Drawn,
    tool: Tool,
    color: Color,
    is_mirrored: bool,
    /// The last square of the stroke you're drawing
    last: Option<(i32, i32)>,
    done: Vec<Step>,
    undone: Vec<Step>,
}

impl Default for Designer {
    fn default() -> Self {
        Self { which: Drawn::Arrow, tool: Tool::Pencil, color: rgb(0x5CF0FF), is_mirrored: false, last: None, done: Vec::new(), undone: Vec::new() }
    }
}

impl Designer {
    /// Call this before something changes.
    fn remember(&mut self, cursors: &Cursors) {
        const MOST: usize = 60;
        self.done.push((self.which, cursors.drawings.get(&self.which).cloned()));
        self.undone.clear();
        if self.done.len() > MOST {
            self.done.remove(0);
        }
    }

    fn go(from: &mut Vec<Step>, to: &mut Vec<Step>, cursors: &mut Cursors) -> Option<Drawn> {
        let (which, drawing) = from.pop()?;
        let now = match drawing {
            Some(drawing) => cursors.drawings.insert(which, drawing),
            None => cursors.drawings.remove(&which),
        };
        to.push((which, now));
        Some(which)
    }

    fn undo(&mut self, cursors: &mut Cursors) {
        self.which = Self::go(&mut self.done, &mut self.undone, cursors).unwrap_or(self.which);
    }

    fn redo(&mut self, cursors: &mut Cursors) {
        self.which = Self::go(&mut self.undone, &mut self.done, cursors).unwrap_or(self.which);
    }
}

impl MainView {
    /// You picked a picture to make a cursor of.
    pub(super) fn open_drawing(&mut self, path: &Path) {
        let Some(drawing) = Gpu::new().and_then(|gpu| Painter::new(gpu, 1.0)).ok().and_then(|paint| Drawing::from_file(&paint, path)) else { return };
        self.designer.remember(&self.draft.cursors);
        self.draft.cursors.drawings.insert(self.designer.which, drawing);
    }

    pub(super) fn draw_designer(&mut self, ui: &mut Ui, x: f32, top: f32, w: f32) -> f32 {
        const CANVAS: f32 = 416.0;
        const GRID: f32 = 32.0;
        let (mine, design) = (&mut self.draft.cursors, &mut self.designer);
        let mut y = top;
        ui.heading("Draw it yourself", "What you draw comes instead of the shape", x, y, w);
        y += 32.0;

        let canvas = rect(x, y, CANVAS.min(w * 0.52), CANVAS.min(w * 0.52));
        let (x2, room) = (canvas.right() + 24.0, w - canvas.w - 24.0);
        let mut y2 = y;
        let chosen = Drawn::ALL.iter().position(|(which, ..)| *which == design.which).unwrap_or(0);
        if let Some(i) = ui.choices("Which cursor", rect(x2, y2, room, 32.0), &Drawn::ALL.map(|(_, name, _)| name), chosen) {
            (design.which, design.last) = (Drawn::ALL[i].0, None);
        }
        y2 += 44.0;

        let Some(drawing) = mine.drawings.get(&design.which) else {
            // Nothing drawn yet
            let kind = Drawn::ALL[chosen].2;
            ui.paint.fill(canvas, 8.0, PLATE);
            let size = canvas.w * 0.42;
            let spot = rect(canvas.x + (canvas.w - size) / 2.0, canvas.y + canvas.h * 0.2, size, size);
            cursors::draw(ui.paint, spot, mine, kind, 0.12);
            ui.paint.text("This one is still a shape", rect(canvas.x, canvas.y + canvas.h * 0.72, canvas.w, 22.0), STRONG, Align::Center, TEXT);
            ui.paint.text("Start on the right to draw on it", rect(canvas.x, canvas.y + canvas.h * 0.72 + 22.0, canvas.w, 20.0), NORMAL, Align::Center, SOFT);
            let mut new = None;
            let mut row = |ui: &mut Ui, icon: &str, name: &str, words: &str| {
                let is_clicked = ui.link_row(rect(x2, y2, room, ROW), icon, name, words, None);
                y2 += ROW + GAP;
                is_clicked
            };
            if row(ui, "\u{E70F}", "Start with this shape", "Change its squares") {
                new = Drawing::from_shape(ui.paint, mine, design.which, Drawing::SIDES[0]);
            }
            if row(ui, "\u{E7C3}", "Start empty", "32 by 32 squares") {
                new = Some(Drawing::empty(Drawing::SIDES[0], mine.points_at(kind)));
            }
            if row(ui, "\u{E80A}", "Start with more squares", "This shape in 64 by 64, for fine details") {
                new = Drawing::from_shape(ui.paint, mine, design.which, Drawing::SIDES[1]);
            }
            if row(ui, "\u{E8E5}", "Open a picture…", "A png with nothing behind it works best") {
                ui.wish(Wish::Pick(Pictures::Cursor));
            }
            if let Some(new) = new {
                design.remember(mine);
                mine.drawings.insert(design.which, new);
                ui.again();
            }
            return canvas.bottom().max(y2) + 10.0 - top;
        };

        // The drawing itself
        let side = drawing.side;
        let step = canvas.w / side as f32;
        let me = id("canvas");
        let touch = ui.touch(me, canvas, Pointer::Cross);
        ui.describe(me, Role::Box, "Your drawing", canvas, format!("{side} by {side} squares"), false);
        let (mx, my) = ui.mouse();
        let square = (((mx - canvas.x) / step).floor() as i32, ((my - canvas.y) / step).floor() as i32);
        board(ui.paint, canvas);
        if let Some(picture) = ui.paint.keep(("canvas", &drawing.squares), || drawing.picture(ui.paint).ok_or_else(windows_core::Error::empty)) {
            ui.paint.sharp_picture(&picture, canvas);
        }
        for i in 1..side {
            // With small squares only every fourth line, or you'd see more lines than drawing.
            let is_big = i % (side / 8) == 0;
            if is_big || side <= GRID as usize {
                let ink = white(if is_big { 0.17 } else { 0.07 });
                let at = i as f32 * step;
                ui.paint.fill(rect(canvas.x + at, canvas.y, 1.0, canvas.h), 0.0, ink);
                ui.paint.fill(rect(canvas.x, canvas.y + at, canvas.w, 1.0), 0.0, ink);
            }
        }
        if design.is_mirrored {
            ui.paint.fill(rect(canvas.x + canvas.w / 2.0 - 1.0, canvas.y, 2.0, canvas.h), 0.0, SKY.with(0.7));
        }
        let point = rect(canvas.x + drawing.point.0 as f32 * step, canvas.y + drawing.point.1 as f32 * step, step, step);
        ui.paint.outline(point.inset(-1.5), 2.0, 2.0, black(0.8));
        ui.paint.outline(point, 1.0, 1.5, rgb(0xFF5A6E));
        if touch.is_over {
            let spot = rect(canvas.x + square.0 as f32 * step, canvas.y + square.1 as f32 * step, step, step);
            if design.tool == Tool::Pencil {
                ui.paint.fill(spot, 0.0, design.color.with(0.8));
            }
            ui.paint.outline(spot, 0.0, 1.5, white(0.9));
        }
        ui.paint.outline(canvas, 0.0, 1.0, white(0.25));

        // What the mouse does to it
        if touch.is_down {
            if design.last.is_none() {
                match design.tool {
                    Tool::Pick => {
                        if let Some([r, g, b, _]) = drawing.at(square.0, square.1).filter(|s| s[3] > 0) {
                            design.color = Color { r, g, b, a: 1.0 };
                        }
                    }
                    _ => design.remember(mine),
                }
            }
            let color = [design.color.r, design.color.g, design.color.b, 255];
            let ink = if design.tool == Tool::Eraser { [0; 4] } else { color };
            let is_new = design.last != Some(square);
            if let Some(drawing) = mine.drawings.get_mut(&design.which).filter(|_| is_new) {
                let last = side as i32 - 1;
                match design.tool {
                    Tool::Pencil | Tool::Eraser => drawing.line(design.last.unwrap_or(square), square, |d, x, y| {
                        d.set(x, y, ink);
                        if design.is_mirrored {
                            d.set(last - x, y, ink);
                        }
                    }),
                    Tool::Fill if design.last.is_none() => drawing.fill(square.0, square.1, ink),
                    Tool::Point => drawing.point = (square.0.clamp(0, last) as usize, square.1.clamp(0, last) as usize),
                    Tool::Fill | Tool::Pick => {}
                }
            }
            design.last = Some(square);
        } else {
            design.last = None;
        }
        match ui.key(me) {
            Some(Key::Command('Z')) => design.undo(mine),
            Some(Key::Command('Y')) => design.redo(mine),
            _ => {}
        }

        // The tools
        let wide = (room - 4.0 * 6.0) / 5.0;
        for (i, (tool, name, icon)) in TOOLS.into_iter().enumerate() {
            let place = rect(x2 + i as f32 * (wide + 6.0), y2, wide, 38.0);
            let me = id(name) ^ id("tool");
            let touch = ui.touch(me, place, Pointer::Hand);
            ui.describe(me, Role::Choice, name, place, String::new(), tool == design.tool);
            let on = ui.glide(me ^ 2, (tool == design.tool) as u8 as f32, 20.0);
            let over = ui.glide(me ^ 4, touch.is_over as u8 as f32, 20.0);
            ui.paint.fill(place, 7.0, white(0.07 + 0.05 * over));
            if on > 0.0 {
                ui.paint.fill(place, 7.0, Ink::corner_to_corner(place, &ACCENT.map(|(at, c)| (at, c.with(on)))));
            }
            ui.paint.text(icon, place, Font::icons(16.0), Align::Center, if on > 0.5 { rgb(0x08101C) } else { TEXT });
            if touch.has_focus {
                ui.focus_ring(place, 7.0);
            }
            ui.tip(me, place, name, &touch);
            if touch.is_clicked {
                design.tool = tool;
            }
        }
        y2 += 38.0 + 14.0;
        self.pickers.pencil.set(design.color);
        if let Some(color) = self.pickers.pencil.draw(ui, x2, y2, room) {
            design.color = color;
            if matches!(design.tool, Tool::Eraser | Tool::Point | Tool::Pick) {
                design.tool = Tool::Pencil;
            }
        }
        y2 += ColorPicker::HEIGHT + 12.0;
        ui.check("Draw both sides at once", x2, y2, &mut design.is_mirrored);
        y2 += 34.0;

        // Undo, start over and so on
        let half = (room - 8.0) / 2.0;
        let place = |i: usize| rect(x2 + (i % 2) as f32 * (half + 8.0), y2 + (i / 2) as f32 * 40.0, half, 32.0);
        ui.enabled(!design.done.is_empty(), |ui| {
            if ui.button("Undo", place(0)) {
                design.undo(mine);
            }
        });
        ui.enabled(!design.undone.is_empty(), |ui| {
            if ui.button("Redo", place(1)) {
                design.redo(mine);
            }
        });
        if ui.button("Clear", place(2)) {
            design.remember(mine);
            if let Some(drawing) = mine.drawings.get_mut(&design.which) {
                drawing.squares.fill([0; 4]);
            }
        }
        if ui.button("Open a picture…", place(3)) {
            ui.wish(Wish::Pick(Pictures::Cursor));
        }
        if ui.button("Back to the shape", place(4)) {
            design.remember(mine);
            mine.drawings.remove(&design.which);
            ui.again();
        }
        y2 += 3.0 * 40.0;
        canvas.bottom().max(y2) + 10.0 - top
    }
}

/// The gray squares everyone knows as "nothing here"
fn board(paint: &Painter, area: Rect) {
    const COUNT: usize = 16;
    paint.fill(area, 0.0, rgb(0x2A303C));
    let step = area.w / COUNT as f32;
    for i in 0..COUNT * COUNT {
        let (x, y) = (i % COUNT, i / COUNT);
        if (x + y) % 2 == 0 {
            paint.fill(rect(area.x + x as f32 * step, area.y + y as f32 * step, step, step), 0.0, rgb(0x343B49));
        }
    }
}
