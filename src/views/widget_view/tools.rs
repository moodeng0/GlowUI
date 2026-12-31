//! Things you use: the to do list, notes and the timer.

use super::*;
use crate::{
    extras::widgets::{MOST_TASKS, TIMER, Task},
    ui::{Event, widgets::NORMAL},
};
use std::time::Duration;

fn left_to_do(tasks: &[Task]) -> String {
    let left = tasks.iter().filter(|t| !t.is_done).count();
    if tasks.is_empty() { String::new() } else if left == 0 { "All done".into() } else { format!("{left} left") }
}

fn task_row(area: Rect, i: usize) -> Rect {
    rect(area.x + EDGE, area.y + 40.0 + i as f32 * 30.0, area.w - 2.0 * EDGE, 28.0)
}

/// Returns true if you changed something.
pub(super) fn tasks(ui: &mut Ui, area: Rect, tasks: &mut Vec<Task>, shine: Shine) -> bool {
    let before = tasks.clone();
    heading(ui.paint, area, "To do", &left_to_do(tasks));
    // There's always an empty line at the end. As soon as you type in it, it's a task like the others.
    for i in 0..(tasks.len() + 1).min(MOST_TASKS) {
        let row = task_row(area, i);
        let circle = rect(row.x, row.middle() - 9.0, 18.0, 18.0);
        let me = id("done").wrapping_add(16 * i as u64);
        if let Some(task) = tasks.get_mut(i) {
            let touch = ui.touch(me, circle.inset(-3.0), Pointer::Hand);
            ui.describe(me, Role::Check, &task.text, circle, String::new(), task.is_done);
            if touch.is_clicked {
                task.is_done = !task.is_done;
            }
        }
        let box_id = format!("Task {}", i + 1);
        let text = tasks.get(i).map_or(String::new(), |t| t.text.clone());
        let has_keyboard = ui.state.focus() == id(&box_id);
        let place = rect(row.x + 24.0, row.y, row.w - 24.0, row.h);
        if has_keyboard || text.is_empty() || !tasks.get(i).is_some_and(|t| t.is_done) {
            if let Some(typed) = ui.line_box(&box_id, place, &text, 60) {
                match tasks.get_mut(i) {
                    Some(task) => task.text = typed,
                    None if !typed.is_empty() => tasks.push(Task { text: typed, is_done: false }),
                    None => {}
                }
            }
        }
        if text.is_empty() && !has_keyboard {
            ui.paint.text("Add something", place.inset_by(4.0, 0.0), NORMAL, Align::Left, FAINT);
        }
        let done = tasks.get(i).map_or(0.0, |t| t.is_done as u8 as f32);
        let done = ui.glide(me ^ 2, done, 16.0);
        draw_task(ui.paint, row, tasks.get(i), done, shine);
    }
    // An empty one is gone as soon as you click somewhere else.
    let typing = (0..MOST_TASKS).find(|i| ui.state.focus() == id(&format!("Task {}", i + 1)));
    let mut i = 0;
    tasks.retain(|task| {
        i += 1;
        !task.text.is_empty() || typing == Some(i - 1)
    });
    *tasks != before
}

/// The circle, and the words of a task that's done. The others are in a box you can type in.
fn draw_task(paint: &Painter, row: Rect, task: Option<&Task>, done: f32, shine: Shine) {
    let circle = rect(row.x, row.middle() - 9.0, 18.0, 18.0);
    let (x, y) = (circle.x + 9.0, circle.middle());
    let Some(task) = task else { return paint.ring(x, y, 18.0, 1.5, white(0.28)) };
    if done < 1.0 {
        paint.ring(x, y, 18.0, 1.5, white(0.7 * (1.0 - done)));
    }
    if done > 0.0 {
        paint.turned(0.0, 0.6 + 0.4 * done, (x, y), || {
            paint.fill(circle, 9.0, Shine(shine.0.with(done), shine.1.with(done)).corner(circle));
            paint.line(&[(x - 4.0, y), (x - 1.0, y + 3.0), (x + 4.5, y - 3.5)], 1.8, shine.words().with(done));
        });
    }
    if task.is_done {
        let words = rect(row.x + 28.0, row.y, row.w - 28.0, row.h);
        paint.text(&task.text, words, NORMAL, Align::Left, white(1.0 - 0.5 * done));
        let wide = paint.measure(&task.text, NORMAL).0.min(words.w);
        paint.fill(rect(words.x, row.middle(), wide * done, 1.0), 0.0, white(0.5));
    }
}

pub(super) fn tasks_sample(paint: &Painter, area: Rect, shine: Shine) {
    let task = |text: &str, is_done| Task { text: text.into(), is_done };
    let tasks = [task("Water the plants", true), task("Call grandma", false), task("Buy milk", false), task("Tidy the desktop", false)];
    heading(paint, area, "To do", &left_to_do(&tasks));
    for (i, task) in tasks.iter().enumerate() {
        let row = task_row(area, i);
        draw_task(paint, row, Some(task), task.is_done as u8 as f32, shine);
        if !task.is_done {
            paint.text(&task.text, rect(row.x + 28.0, row.y, row.w - 28.0, row.h), NORMAL, Align::Left, WORDS);
        }
    }
}

// ---- Notes ----

const NOTE: Font = Font::new(14.0);
const MOST_LETTERS: usize = 4000;

fn note_place(area: Rect) -> Rect {
    rect(area.x + EDGE, area.y + 40.0, area.w - 2.0 * EDGE, area.h - 52.0)
}

pub(super) fn notes(ui: &mut Ui, area: Rect, note: &str, scroll: &mut f32) -> Option<String> {
    heading(ui.paint, area, "Notes", "");
    let place = note_place(area);
    let changed = ui.note_box("Notes", place, note, MOST_LETTERS, scroll, NOTE, WORDS);
    if note.is_empty() && ui.state.focus() != id("Notes") {
        ui.paint.text("Click here to write", rect(place.x, place.y, place.w, 20.0), NOTE, Align::Left, FAINT);
    }
    changed
}

pub(super) fn notes_sample(paint: &Painter, area: Rect) {
    heading(paint, area, "Notes", "");
    paint.paragraph("Ideas for the weekend:\n– picnic at the lake\n– fix the bike\n– movie night with popcorn", note_place(area), NOTE, WORDS);
}

// ---- The timer ----

/// Returns true if you changed something.
pub(super) fn timer(ui: &mut Ui, area: Rect, shine: Shine) -> bool {
    let Ok(mut timer) = TIMER.lock() else { return false };
    let (left, runs, is_done) = (timer.left(), timer.runs(), timer.is_done());
    let part = left.as_secs_f32() / timer.length.as_secs_f32().max(1.0);
    let part = ui.glide(id("time left"), part.clamp(0.0, 1.0), if runs { 6.0 } else { 14.0 });
    // It breathes until you've seen it.
    let shines = if is_done { 0.5 - 0.5 * (ui.turn(1.4) * std::f32::consts::TAU).cos() } else { 0.0 };
    draw_timer(ui.paint, area, left, part, shines, is_done, shine);

    let mut is_changed = false;
    let place = |i: f32| rect(area.x + area.w / 2.0 - 78.0 + i * 40.0 + 1.0, area.bottom() - 46.0, 34.0, 34.0);
    if icon_button(ui, "One minute less", place(0.0), "\u{E738}", 13.0) {
        timer.add(-1);
        is_changed = true;
    }
    let (name, icon) = if is_done { ("Stop", "\u{E73E}") } else if runs { ("Pause", "\u{E769}") } else { ("Start", "\u{E768}") };
    if icon_button(ui, name, place(1.0), icon, 17.0) {
        if is_done { timer.reset() } else { timer.start_or_stop() }
        is_changed = true;
    }
    if icon_button(ui, "Start over", place(2.0), "\u{E72C}", 15.0) {
        timer.reset();
        is_changed = true;
    }
    if icon_button(ui, "One minute more", place(3.0), "\u{E710}", 14.0) {
        timer.add(1);
        is_changed = true;
    }
    if let Some(Event::Wheel(turns)) = ui.event()
        && !runs
    {
        timer.add(turns.signum() as i64);
        is_changed = true;
    }
    if is_changed {
        ui.again();
    }
    is_changed
}

fn draw_timer(paint: &Painter, area: Rect, left: Duration, part: f32, shines: f32, is_done: bool, shine: Shine) {
    let (x, y, size) = (area.x + area.w / 2.0, area.y + 88.0, 140.0);
    let ring = rect(x - size / 2.0, y - size / 2.0, size, size);
    if shines > 0.0 {
        super::super::light(paint, ring.inset(-20.0), shine.middle(), 0.55 * shines);
    }
    paint.ring(x, y, size, 7.0, EMPTY);
    if is_done {
        paint.ring(x, y, size, 7.0, shine.down(ring));
    } else if part > 0.002 {
        arc(paint, (x, y), size, 7.0, part, shine.down(ring));
    }
    // Whole seconds, and it shows 0:00 only when it's over.
    let seconds = left.as_secs_f32().ceil() as u64;
    let words = if is_done {
        "Done".to_string()
    } else if seconds >= 3600 {
        format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    };
    let place = rect(x - 58.0, y - 26.0, 116.0, 52.0);
    paint.text(&words, place, paint.fitted(&words, Font::semibold(34.0), place.w), Align::Center, WORDS);
}

pub(super) fn timer_sample(paint: &Painter, area: Rect, shine: Shine) {
    draw_timer(paint, area, Duration::from_secs(214), 0.71, 0.0, false, shine);
    for (i, icon) in ["\u{E738}", "\u{E769}", "\u{E72C}", "\u{E710}"].into_iter().enumerate() {
        paint.text(icon, rect(area.x + area.w / 2.0 - 77.0 + i as f32 * 40.0, area.bottom() - 46.0, 34.0, 34.0), Font::icons(15.0), Align::Center, WORDS);
    }
}
