//! The widgets themselves. The same drawing is used for the small pictures in the main window.

mod clock;
mod music;
mod pc;
mod photos;
mod sky;
mod tools;

use super::{wallpaper::Wallpaper, window_picture::Desktop};
use crate::{
    app::{Shared, Wish, Workers},
    extras::{
        music::Music,
        weather::{self, Report},
        widgets::{Kind, Widgets},
    },
    folders::look::Glass,
    settings::Settings,
    system::time,
    ui::{Pointer, Role, Ui, id, paint::*, window::View},
};
use std::rc::Rc;
use windows_numerics::Matrix3x2;

pub use clock::ClockParts;

const EDGE: f32 = 16.0;
/// Bright enough for any wallpaper behind the glass
const WORDS: Color = white(1.0);
const LESS: Color = white(0.72);
const FAINT: Color = white(0.45);
/// The empty part of a ring or a bar
const EMPTY: Color = white(0.16);

/// The two colors of everything that stands out
#[derive(Clone, Copy)]
struct Shine(Color, Color);

impl Shine {
    fn stops(self) -> [(f32, Color); 2] {
        [(0.0, self.0), (1.0, self.1)]
    }
    fn corner(self, area: Rect) -> Ink {
        Ink::corner_to_corner(area, &self.stops())
    }
    fn down(self, area: Rect) -> Ink {
        Ink::down(area, &self.stops())
    }
    fn across(self, area: Rect) -> Ink {
        Ink::across(area, &self.stops())
    }
    fn middle(self) -> Color {
        mix(self.0, self.1, 0.5)
    }
    /// For words on top of it
    fn words(self) -> Color {
        let c = self.middle();
        if c.r as u32 * 3 + c.g as u32 * 6 + c.b as u32 > 1150 { rgb(0x08101C) } else { white(1.0) }
    }
}

pub(super) fn mix(a: Color, b: Color, part: f32) -> Color {
    let one = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * part).round() as u8;
    Color { r: one(a.r, b.r), g: one(a.g, b.g), b: one(a.b, b.b), a: a.a + (b.a - a.a) * part }
}

/// What each kind remembers between two frames
enum Part {
    Clock(ClockParts),
    Lyrics(music::Reel),
    Computer(pc::Computer),
    Speed(pc::Speed),
    Disks(pc::Disks),
    Photos(photos::Show),
    Notes { scroll: f32 },
    /// The others don't have to remember anything.
    Nothing,
}

pub struct WidgetView {
    kind: Kind,
    settings: Shared<Settings>,
    workers: Rc<Workers>,
    part: Part,
    /// The same widget on another screen. That one follows the first one.
    is_copy: bool,
}

impl WidgetView {
    pub fn new(kind: Kind, settings: Shared<Settings>, workers: Rc<Workers>, is_copy: bool) -> Self {
        let part = match kind {
            Kind::Clock => Part::Clock(ClockParts::default()),
            Kind::Lyrics => Part::Lyrics(music::Reel::default()),
            Kind::Computer => Part::Computer(pc::Computer::default()),
            Kind::Speed => Part::Speed(pc::Speed::default()),
            Kind::Disks => Part::Disks(pc::Disks::default()),
            Kind::Photos => Part::Photos(photos::Show::default()),
            Kind::Notes => Part::Notes { scroll: 0.0 },
            _ => Part::Nothing,
        };
        Self { kind, settings, workers, part, is_copy }
    }
}

impl View for WidgetView {
    fn draw(&mut self, ui: &mut Ui) {
        let area = rect(0.0, 0.0, ui.width, ui.height);
        let shared = self.settings.clone();
        let mut settings = shared.borrow_mut();
        let settings = &mut *settings;
        let look = settings.widgets.clone();
        let shine = Shine(look.accent, look.accent2);
        let player = &self.workers.player;
        match (&mut self.part, self.kind) {
            (Part::Clock(parts), _) => parts.draw(ui, area, &look.clock, shine),
            (Part::Lyrics(reel), _) => reel.draw(ui, area, &player.now(), shine),
            (Part::Computer(part), _) => part.draw(ui, area, shine),
            (Part::Speed(part), _) => part.draw(ui, area, shine),
            (Part::Disks(part), _) => part.draw(ui, area, shine),
            (Part::Photos(show), _) => show.draw(ui, area, &look.photos),
            (Part::Notes { scroll }, _) => {
                if let Some(note) = tools::notes(ui, area, &settings.note, scroll) {
                    settings.note = note;
                    settings.save();
                    ui.wish(Wish::RedrawWidgets);
                }
            }
            (_, Kind::Music) => {
                if let Some(button) = music::song(ui, area, &player.now(), &settings.music, shine) {
                    player.press(button);
                }
            }
            (_, Kind::ToDo) => {
                if tools::tasks(ui, area, &mut settings.tasks, shine) {
                    settings.save();
                    ui.again();
                    ui.wish(Wish::RedrawWidgets);
                }
            }
            (_, Kind::Timer) => {
                if tools::timer(ui, area, shine) {
                    ui.wish(Wish::RedrawWidgets);
                }
            }
            (_, Kind::Weather) => sky::draw(ui.paint, area, &self.workers.weather.now(&look.town), look.is_fahrenheit),
            _ => clock::calendar(ui.paint, area, shine),
        }
        ui.paint.outline(area.inset(0.5), 7.5, 1.0, white(0.16));
    }

    fn widget_glass(&self) -> (bool, Color) {
        let settings = self.settings.borrow();
        (settings.widgets.blurs, settings.widgets.color.with(settings.widgets.tint as f32))
    }

    fn can_move(&self) -> bool {
        !self.is_copy && self.settings.try_borrow().is_ok_and(|s| !s.widgets.is_locked)
    }

    fn has_text(&self) -> bool {
        matches!(self.kind, Kind::ToDo | Kind::Notes)
    }

    fn every(&self) -> u32 {
        match self.kind {
            Kind::Clock | Kind::Calendar | Kind::Computer | Kind::Speed | Kind::Photos | Kind::Music => 1000,
            Kind::Timer => 250,
            Kind::Disks | Kind::Weather => 30_000,
            Kind::Lyrics | Kind::ToDo | Kind::Notes => 0,
        }
    }

    fn tick(&mut self) -> Option<Wish> {
        // Every screen can have a timer, but there's only one bell.
        let rings = self.kind == Kind::Timer && crate::extras::widgets::TIMER.lock().is_ok_and(|mut timer| timer.rings());
        rings.then_some(Wish::Ring)
    }

    fn moved(&mut self, x: i32, y: i32) -> Option<Wish> {
        let mut settings = self.settings.borrow_mut();
        let widget = settings.widgets.list.iter_mut().find(|w| w.kind == self.kind)?;
        if widget.place == Some((x, y)) {
            return None;
        }
        widget.place = Some((x, y));
        settings.save();
        settings.widgets.is_everywhere.then_some(Wish::PlaceWidgets)
    }
}

// ---- Drawing ----

fn heading(paint: &Painter, area: Rect, words: &str, more: &str) {
    paint.text(words, rect(area.x + EDGE, area.y + 11.0, area.w - 2.0 * EDGE, 22.0), Font::semibold(15.0), Align::Left, WORDS);
    paint.text(more, rect(area.x + EDGE, area.y + 11.0, area.w - 2.0 * EDGE, 22.0), Font::new(12.0), Align::Right, LESS);
}

/// Part of a circle, from the top and to the right. `part` goes from 0 to 1.
fn arc(paint: &Painter, (x, y): (f32, f32), size: f32, thickness: f32, part: f32, ink: impl Into<Ink>) {
    use std::f32::consts::TAU;
    let count = (part * 90.0).ceil().max(1.0) as usize;
    let far = (size - thickness) / 2.0;
    let line: Vec<_> = (0..=count).map(|n| (part * n as f32 / count as f32 - 0.25) * TAU).map(|a| (x + a.cos() * far, y + a.sin() * far)).collect();
    paint.line(&line, thickness, ink);
}

/// A round button with only an icon. Returns true if it was clicked.
fn icon_button(ui: &mut Ui, name: &str, place: Rect, icon: &str, size: f32) -> bool {
    let me = id(name) ^ id("widget button");
    let touch = ui.touch(me, place, Pointer::Hand);
    ui.describe(me, Role::Button, name, place, String::new(), false);
    let over = ui.glide(me ^ 2, touch.is_over as u8 as f32, 18.0);
    let press = ui.glide(me ^ 4, if touch.is_down { 0.86 } else { 1.0 }, 26.0);
    let middle = (place.x + place.w / 2.0, place.middle());
    ui.paint.dot(middle.0, middle.1, place.w * (0.8 + 0.2 * over), white(0.16 * over));
    ui.paint.turned(0.0, press, middle, || ui.paint.text(icon, place, Font::icons(size), Align::Center, WORDS));
    touch.is_clicked
}

/// For the cards: the widget on your wallpaper, as big as fits.
pub fn small(ui: &mut Ui, wallpaper: &Wallpaper, frame: Rect, kind: Kind, look: &Widgets, song: &Music, workers: &Workers) {
    on_desktop(ui, wallpaper, frame, kind.size(look), look, |ui, area| {
        let shine = Shine(look.accent, look.accent2);
        match kind {
            Kind::Clock => clock::still(ui.paint, area, &look.clock, shine),
            Kind::Calendar => clock::calendar(ui.paint, area, shine),
            Kind::Computer => pc::computer(ui.paint, area, [0.18, 0.46, 0.63], shine),
            Kind::Speed => pc::speed_sample(ui.paint, area, shine),
            Kind::Disks => pc::disks(ui.paint, area, &crate::extras::widgets::disks(), shine),
            Kind::Music => music::song_still(ui.paint, area, &workers.player.now(), song, shine),
            Kind::Lyrics => music::lyrics_sample(ui.paint, area, shine),
            Kind::Weather => {
                let town = if look.town.trim().is_empty() { "Your town" } else { look.town.trim() };
                sky::draw(ui.paint, area, &Report::Here(weather::sample(town)), look.is_fahrenheit);
            }
            Kind::Photos => photos::still(ui.paint, area, &look.photos),
            Kind::ToDo => tools::tasks_sample(ui.paint, area, shine),
            Kind::Notes => tools::notes_sample(ui.paint, area),
            Kind::Timer => tools::timer_sample(ui.paint, area, shine),
        }
    });
}

/// One of the clocks, for choosing between them.
pub fn small_clock(ui: &mut Ui, wallpaper: &Wallpaper, frame: Rect, look: &Widgets) {
    on_desktop(ui, wallpaper, frame, Kind::Clock.size(look), look, |ui, area| clock::still(ui.paint, area, &look.clock, Shine(look.accent, look.accent2)));
}

fn on_desktop(ui: &mut Ui, wallpaper: &Wallpaper, frame: Rect, (w, h): (f32, f32), look: &Widgets, draw: impl FnOnce(&mut Ui, Rect)) {
    let paint = ui.paint;
    let scale = ((frame.w - 24.0) / w).min((frame.h - 18.0) / h).min(0.9);
    let (wide, high) = (w * scale, h * scale);
    let place = rect(frame.x + (frame.w - wide) / 2.0, frame.y + (frame.h - high) / 2.0, wide, high);
    paint.inside(frame, 6.0, 1.0, || {
        let desktop = Desktop::new(paint, wallpaper, frame);
        paint.shadow(place, 8.0 * scale);
        let glass = if look.blurs { Glass::Blur } else { Glass::Clear };
        paint.inside(place, 8.0 * scale, 1.0, || {
            desktop.glass(glass, look.color, look.tint as f32);
            paint.moved(Matrix3x2 { m11: scale, m12: 0.0, m21: 0.0, m22: scale, m31: place.x, m32: place.y }, || draw(ui, rect(0.0, 0.0, w, h)));
        });
        paint.outline(place, 8.0 * scale, 1.0, white(0.18));
    });
    paint.outline(frame, 6.0, 1.0, white(0.14));
}
