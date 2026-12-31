//! The main window. Everything you pick only changes the pictures, until you click Apply.

mod cursors;
mod designer;
mod explorer;
mod face;
mod home;
mod music;
mod options;
mod search;
mod taskbar;
mod widgets;
mod windows;

pub use music::cover;

use super::{DEEP, SKY, bar_picture::BarPicture, color_picker::ColorPicker, dark_layer, light, logo, uses_glass, wallpaper::Wallpaper};
use crate::{
    app::{self, BACKUP, FOLDER_NEWS, NEWS, PICTURES, Pictures, SONG, Shared, TASK_NEWS, USE_NORMAL, Wish, Workers},
    extras::{apps::{self, Apps}, cursors::Cursors, music::Music, palette::Found, scheme::{self, Scheme}, widgets::Widgets},
    folders::{look::{Extras, Glass, WindowLook, for_helper}, options::Options, task_manager::{Permission, TaskNews}},
    settings::{Settings, starts_with_windows},
    system,
    taskbar::{
        look::{Corner, Look, Popups, Style},
        place::Place,
        styler::{State, is_supported},
    },
    ui::{Event, Key, Pointer, Role, Ui, Wanted, id, paint::*, widgets::*, window::View},
};
use std::{path::PathBuf, rc::Rc};
use windows_numerics::Matrix3x2;

/// Everything you can change.
#[derive(Clone, PartialEq)]
struct Draft {
    look: Look,
    place: Place,
    corner: Corner,
    windows: WindowLook,
    explorer: Extras,
    options: Options,
    apps: Apps,
    music: Music,
    cursors: Cursors,
    widgets: Widgets,
    /// A new one, or nothing to keep the one you have
    wallpaper: Option<PathBuf>,
}

impl Draft {
    fn from(settings: &Settings) -> Self {
        Self {
            look: settings.look(),
            place: Place::now(),
            corner: settings.corner(),
            windows: settings.windows,
            explorer: settings.explorer,
            options: Options::now(),
            apps: settings.apps.clone(),
            music: settings.music,
            cursors: settings.cursors.clone(),
            widgets: settings.widgets.clone(),
            wallpaper: None,
        }
    }

    /// True if you couldn't tell this part from the other one.
    fn is_same(&self, other: &Self, page: Page) -> bool {
        match page {
            Page::Home => self.wallpaper == other.wallpaper,
            Page::Options => true,
            Page::Windows => self.windows == other.windows && self.apps == other.apps,
            Page::Explorer => self.explorer == other.explorer && self.options == other.options,
            Page::Taskbar => self.look.looks_like(&other.look) && self.place == other.place,
            Page::Clock => {
                let rest = |c: &Corner| Corner { popups: other.corner.popups, quick: other.corner.quick, face: other.corner.face, ..*c };
                rest(&self.corner) == rest(&other.corner) && self.corner.face.looks_like(&other.corner.face)
            }
            Page::Popups => self.corner.popups == other.corner.popups && self.corner.quick.looks_like(&other.corner.quick),
            Page::Music => self.music == other.music,
            Page::Cursors => self.cursors.looks_like(&other.cursors),
            Page::Widgets => self.widgets.looks_like(&other.widgets),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Home,
    Windows,
    Explorer,
    Taskbar,
    Clock,
    Popups,
    Music,
    Cursors,
    Widgets,
    Options,
}

impl Page {
    /// With its icon, and what you can do there
    const ALL: [(Page, &str, &str, &str); 10] = [
        (Page::Home, "Home", "\u{E80F}", "Start with your wallpaper or a theme, then change anything you like."),
        (Page::Windows, "Windows", "\u{E737}", "What should your windows be made of?"),
        (Page::Explorer, "Explorer", "\u{E8B7}", "Small things that make your folders nicer."),
        (Page::Taskbar, "Taskbar", "\u{E90E}", "Glass, shape and color. Try anything, the real one waits for Apply."),
        (Page::Clock, "Clock", "\u{E823}", "Its letters, its colors, and everything next to it."),
        (Page::Popups, "Pop-ups", "\u{E8A7}", "Start, quick settings, notifications and the calendar."),
        (Page::Music, "Music", "\u{E8D6}", "See what's playing on your taskbar, and skip or pause it there."),
        (Page::Cursors, "Cursors", "\u{E8B0}", "Mouse cursors in any shape and color. You can even draw them."),
        (Page::Widgets, "Widgets", "\u{F246}", "Small things on your desktop. Drag them where you like."),
        (Page::Options, "Settings", "\u{E713}", "How GlowUI itself works. These change right away."),
    ];

    fn name(self) -> &'static str {
        Self::ALL.iter().find(|(page, ..)| *page == self).map_or("", |(_, name, ..)| name)
    }

    fn icon(self) -> &'static str {
        Self::ALL.iter().find(|(page, ..)| *page == self).map_or("", |(_, _, icon, _)| icon)
    }
}

pub struct MainView {
    settings: Shared<Settings>,
    workers: Rc<Workers>,
    /// What the window shows
    draft: Draft,
    /// What Windows really has
    applied: Draft,
    state: State,
    folder_state: State,
    tasks: TaskNews,
    is_moving: bool,
    could_not_move: bool,
    page: Page,
    scroll: Scroll,
    search: search::Search,
    wallpaper: Wallpaper,
    picture: BarPicture,
    pickers: Pickers,
    /// The colors in the wallpaper, and the looks made from them
    colors: Vec<Found>,
    schemes: Vec<Scheme>,
    /// Which wallpaper those are from
    colors_of: Option<Wallpaper>,
    designer: designer::Designer,
    /// Which of the colors you're changing: the second one of a clock, one of the widgets', one of the cursors'
    is_second_color: bool,
    /// On the page for pop-ups: the buttons in quick settings, instead of the glass
    is_for_quick: bool,
    widget_color: usize,
    cursor_color: usize,
    screens: usize,
    /// You just went to another page, and it moves in.
    is_new_page: bool,
    /// The programs with an open window
    open_apps: Vec<apps::App>,
    /// The settings of Glowbar, if you have it
    from_glowbar: Option<Settings>,
    // The page with settings
    starts: bool,
    /// Dragging the slider would save the file a hundred times, so that waits until you let go.
    must_save: bool,
}

struct Pickers {
    face: ColorPicker,
    music: ColorPicker,
    taskbar: ColorPicker,
    popups: ColorPicker,
    quick: ColorPicker,
    windows: ColorPicker,
    cursors: ColorPicker,
    /// For drawing
    pencil: ColorPicker,
    widgets: ColorPicker,
}

const TITLE: f32 = 52.0;
const FOOTER: f32 = 62.0;
const EDGE: f32 = 28.0;
const SIDE: f32 = 196.0;
const RIGHT_SIDE: f32 = 316.0;
/// How wide the box at the top is
const SEARCH: f32 = 320.0;
/// How high a row with a switch is, and how far apart they are
const ROW: f32 = 54.0;
const GAP: f32 = 6.0;
const GOOD: Color = rgb(0x2FD68F);
const WAITING: Color = rgb(0xF5C842);
const BAD: Color = rgb(0xFF6B5E);
const QUIET: Color = rgb(0x7F8798);

fn percent(value: f64) -> String {
    format!("{:.0}%", value * 100.0)
}

fn whole(value: f64) -> String {
    format!("{value:.0}")
}

/// Choices with words only, in a few columns. Returns the one you just picked, and how tall they are together.
fn tiles(ui: &mut Ui, group: &str, words: &[String], chosen: usize, area: Rect, columns: usize) -> (Option<usize>, f32) {
    const HIGH: f32 = 32.0;
    const APART: f32 = 6.0;
    let wide = (area.w - APART * (columns - 1) as f32) / columns as f32;
    let high = words.len().div_ceil(columns) as f32 * (HIGH + APART) - APART;
    ui.notice(id(group), group, Rect { h: high, ..area });
    let mut picked = None;
    for (i, word) in words.iter().enumerate() {
        let me = id(group).wrapping_add(16 * (i as u64 + 1));
        let place = rect(area.x + (i % columns) as f32 * (wide + APART), area.y + (i / columns) as f32 * (HIGH + APART), wide, HIGH);
        let touch = ui.touch(me, place, Pointer::Hand);
        ui.describe(me, Role::Choice, &format!("{group}: {word}"), place, String::new(), i == chosen);
        let over = ui.glide(me ^ 2, touch.is_over as u8 as f32, 20.0);
        let is_on = ui.glide(me ^ 4, (i == chosen) as u8 as f32, 18.0);
        ui.paint.fill(place, 6.0, white(0.055 + 0.04 * over + 0.05 * is_on));
        if is_on > 0.0 {
            ui.paint.outline(place, 6.0, 1.5, Ink::corner_to_corner(place, &ACCENT.map(|(at, c)| (at, c.with(is_on)))));
        }
        let font = ui.paint.fitted(word, if i == chosen { STRONG } else { NORMAL }, wide - 14.0);
        ui.paint.text(word, place, font, Align::Center, TEXT.with(ui.strength()));
        if touch.has_focus {
            ui.focus_ring(place, 6.0);
        }
        if touch.is_clicked && i != chosen {
            picked = Some(i);
        }
    }
    (picked, high)
}

impl MainView {
    pub fn new(settings: Shared<Settings>, workers: Rc<Workers>) -> Self {
        let applied = Draft::from(&settings.borrow());
        let pickers = Pickers {
            face: ColorPicker::new(applied.corner.face.color),
            music: ColorPicker::new(applied.music.color),
            taskbar: ColorPicker::new(applied.look.color),
            popups: ColorPicker::new(applied.corner.popups.color),
            quick: ColorPicker::new(applied.corner.quick.color),
            windows: ColorPicker::new(applied.windows.color),
            cursors: ColorPicker::new(applied.cursors.color),
            pencil: ColorPicker::new(rgb(0x5CF0FF)),
            widgets: ColorPicker::new(applied.widgets.color),
        };
        Self {
            settings,
            workers,
            draft: applied.clone(),
            applied,
            state: State::Normal,
            folder_state: State::Normal,
            tasks: TaskNews::default(),
            is_moving: false,
            could_not_move: false,
            page: Page::Home,
            scroll: Scroll::default(),
            search: search::Search::default(),
            wallpaper: Wallpaper::default(),
            picture: BarPicture::default(),
            pickers,
            colors: Vec::new(),
            schemes: Vec::new(),
            colors_of: None,
            designer: designer::Designer::default(),
            is_second_color: false,
            is_for_quick: false,
            widget_color: 0,
            cursor_color: 0,
            screens: 1,
            is_new_page: true,
            open_apps: Vec::new(),
            from_glowbar: Settings::from_glowbar(),
            starts: starts_with_windows(),
            must_save: false,
        }
    }

    fn is_changed(&self) -> bool {
        Page::ALL.iter().any(|(page, ..)| !self.draft.is_same(&self.applied, *page))
    }

    fn has_failed(&self) -> bool {
        [self.state, self.folder_state].iter().any(|s| matches!(s, State::Failed | State::StoppedToBeSafe))
    }

    /// Task Manager should have glass, but Windows wants to ask you first. That can also happen again after an update.
    fn needs_permission(&self) -> bool {
        self.tasks.permission == Permission::Missing
    }

    /// Makes everything real, and remembers it.
    fn apply(&mut self, ui: Option<&mut Ui>) {
        if self.is_moving {
            return;
        }
        let (new, old) = (&self.draft, &self.applied);
        let changed = |page: Page| !new.is_same(old, page);
        let has_new_widgets = changed(Page::Widgets);
        {
            let mut settings = self.settings.borrow_mut();
            settings.set_look(&new.look);
            settings.set_corner(&new.corner);
            settings.windows = new.windows;
            settings.explorer = new.explorer;
            settings.apps = new.apps.clone();
            settings.music = new.music;
            settings.cursors = new.cursors.clone();
            // You may have moved some since this window took its copy.
            let mut widgets = new.widgets.clone();
            for widget in &mut widgets.list {
                if let Some(mine) = settings.widgets.list.iter().find(|w| w.kind == widget.kind) {
                    widget.place = mine.place;
                }
            }
            settings.widgets = widgets;
            if changed(Page::Cursors) {
                new.cursors.apply(&mut settings.cursors_before);
            }
            if let Some(path) = &new.wallpaper {
                if settings.wallpaper_before.as_ref() == Some(path) {
                    settings.wallpaper_before = None; // this is the one you had
                } else if settings.wallpaper_before.is_none() {
                    settings.wallpaper_before = system::wallpaper_of_main_screen();
                }
                system::set_wallpaper(path);
            }
            settings.save();
        }
        if new.options != old.options {
            new.options.apply();
        }
        if new.apps != old.apps {
            new.apps.apply();
        }
        if changed(Page::Windows) || self.tasks.permission != Permission::Fine {
            self.workers.tasks.apply(&new.windows, true);
        }
        if changed(Page::Windows) || changed(Page::Explorer) || self.folder_state != State::On {
            self.workers.folders.apply(for_helper(&new.windows, &new.explorer));
            self.workers.settings_app.apply(&new.windows);
        }
        let place = (new.place != old.place).then_some(new.place);
        self.is_moving = place.is_some();
        self.workers.taskbar.apply(new.look, new.corner, new.music, place);
        self.workers.listen(&new.music, &new.widgets);
        self.applied = Draft { place: old.place, wallpaper: None, ..new.clone() };
        self.draft.wallpaper = None;
        if has_new_widgets && let Some(ui) = ui {
            ui.wish(Wish::ShowWidgets);
        }
    }

    fn undo(&mut self) {
        self.draft = self.applied.clone();
        self.look_at_wallpaper();
    }

    /// Shows the wallpaper you have or the one you're trying, and finds its colors.
    fn look_at_wallpaper(&mut self) {
        self.wallpaper = match &self.draft.wallpaper {
            Some(path) => Wallpaper::of(Some(path.clone())),
            None => Wallpaper::now(),
        };
        if self.colors_of.as_ref() != Some(&self.wallpaper) {
            self.colors = self.wallpaper.colors();
            self.schemes = scheme::schemes(&self.colors);
            self.colors_of = Some(self.wallpaper.clone());
        }
    }

    /// Windows' own settings can change some of this too.
    fn refresh(&mut self) {
        let now = Place::now();
        if !self.is_moving && now != self.applied.place {
            if self.draft.place == self.applied.place {
                self.draft.place = now;
            }
            self.applied.place = now;
        }
        let now = Options::now();
        if now != self.applied.options {
            if self.draft.options == self.applied.options {
                self.draft.options = now;
            }
            self.applied.options = now;
        }
    }

    fn go_to(&mut self, page: Page) {
        self.page = page;
        self.scroll = Scroll::default();
        self.is_new_page = true;
        if page == Page::Windows {
            self.open_apps = apps::open_now();
        }
    }

    // ---- Drawing ----

    /// Soft light on the glass. It has the logo's colors, unless you've mixed in one of your own.
    fn draw_light(&self, ui: &mut Ui) {
        if !self.settings.borrow().ambient_glow {
            return;
        }
        let look = &self.draft.look;
        let has_own = look.style == Style::Solid || look.style != Style::Normal && look.tint >= 0.05;
        let (top, bottom) = if has_own { (look.color, look.color) } else { (SKY, DEEP) };
        let mut glide = |name: &str, to: Color| {
            let mut part = |n: u64, to: u8| ui.glide(id(name) ^ (n << 8), to as f32, 14.0) as u8;
            Color { r: part(1, to.r), g: part(2, to.g), b: part(3, to.b), a: 1.0 }
        };
        let (top, bottom) = (glide("light at the top", top), glide("light at the bottom", bottom));
        // They float around slowly, but only in the window you're using.
        let turn = if ui.state.is_in_front && !ui.state.is_calm { ui.drift(24.0) } else { ui.turned(24.0) } * std::f32::consts::TAU;
        let (x, y) = (turn.sin() * 90.0, (turn * 2.0).sin() * 46.0);
        light(ui.paint, rect(-320.0 + x, -330.0 + y, 900.0, 620.0), top, 0.24);
        light(ui.paint, rect(ui.width - 480.0 - x, ui.height - 260.0 - y, 820.0, 560.0), bottom, 0.26);
        super::grain(ui);
    }

    fn draw_title(&self, ui: &mut Ui) {
        logo(ui.paint, rect(20.0, 12.0, 28.0, 28.0));
        ui.paint.text("GlowUI", rect(57.0, 0.0, 130.0, TITLE), TITLE_FONT, Align::Left, TEXT);
        let button = |i: f32| rect(ui.width - 46.0 * i, 0.0, 46.0, 36.0);
        let (minimize, maximize, close) = (button(3.0), button(2.0), button(1.0));
        if ui.icon_button("Minimize", minimize, "\u{E921}") {
            ui.wish(Wish::Minimize);
        }
        let (name, icon) = if ui.state.is_maximized { ("Restore", "\u{E923}") } else { ("Maximize", "\u{E922}") };
        if ui.icon_button(name, maximize, icon) {
            ui.wish(Wish::Maximize);
        }
        if ui.icon_button("Close", close, "\u{E8BB}") {
            ui.wish(Wish::Close);
        }
    }

    fn draw_tabs(&mut self, ui: &mut Ui, area: Rect) {
        const HIGH: f32 = 36.0;
        const STEP: f32 = 40.0;
        let is_searching = self.search.is_on();
        for (i, (page, name, icon, _)) in Page::ALL.into_iter().enumerate() {
            // Settings stays at the bottom.
            let y = if page == Page::Options { area.bottom() - 12.0 - HIGH } else { area.y + 6.0 + i as f32 * STEP };
            let place = rect(area.x + 10.0, y, area.w - 20.0, HIGH);
            let is_chosen = page == self.page && !is_searching;
            if is_chosen {
                // The light on the side slides to the page you're on, and gets longer on the way.
                let (quick, slow) = (ui.glide(id("tab light"), y, 22.0), ui.glide(id("tab light") ^ 2, y, 12.0));
                let (top, bottom) = (quick.min(slow) + 9.0, quick.max(slow) + HIGH - 9.0);
                let bar = rect(place.x, top, 3.0, bottom - top);
                light(ui.paint, rect(bar.x - 14.0, bar.y - 10.0, 31.0, bar.h + 20.0), SKY, 0.4);
                ui.paint.fill(bar, 1.5, Ink::down(bar, &ACCENT));
            }
            if ui.side_tab(name, icon, place, is_chosen) {
                self.search.clear();
                self.go_to(page);
                ui.again();
            }
            if !self.draft.is_same(&self.applied, page) {
                ui.paint.dot(place.right() - 14.0, place.middle(), 6.0, WAITING);
            }
        }
    }

    fn draw_page(&mut self, ui: &mut Ui, area: Rect) {
        if self.search.is_on() {
            return self.draw_found(ui, area);
        }
        let Some((_, name, _, words)) = Page::ALL.into_iter().find(|(page, ..)| *page == self.page) else { return };
        if std::mem::take(&mut self.is_new_page) {
            ui.start(id("page"), 0.0);
        }
        // A new page comes up from below, its name first.
        let part = ui.glide(id("page"), 1.0, 10.0);
        let (paint, title) = (ui.paint, (part * 1.6).min(1.0));
        paint.text(name, rect(area.x + 18.0 * (1.0 - title), 42.0, 400.0, 36.0), PAGE_FONT, Align::Left, TEXT.with(title));
        paint.text(words, rect(area.x + 30.0 * (1.0 - title), 79.0, area.w, 20.0), NORMAL, Align::Left, SOFT.with(title));
        let below = rect(area.x, 114.0, area.w, area.bottom() - 114.0);
        if part < 1.0 {
            let lower = Matrix3x2 { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: 0.0, m32: 26.0 * (1.0 - part) };
            let seen = rect(0.0, area.y, ui.width, area.h);
            paint.inside(seen, 0.01, part, || paint.moved(lower, || self.draw_page_content(ui, below)));
        } else {
            self.draw_page_content(ui, below);
        }
    }

    fn draw_page_content(&mut self, ui: &mut Ui, below: Rect) {
        let view = match self.page {
            Page::Taskbar | Page::Clock | Page::Popups => rect(below.right() - RIGHT_SIDE, below.y, RIGHT_SIDE, below.h),
            _ => below,
        };
        self.with_spot(ui, view, |me, ui| me.draw_page_parts(ui, below));
    }

    fn draw_page_parts(&mut self, ui: &mut Ui, below: Rect) {
        // These three have a picture that stays in place, and only their right side can scroll.
        match self.page {
            Page::Taskbar => return self.draw_taskbar(ui, below),
            Page::Clock => return self.draw_clock(ui, below),
            Page::Popups => return self.draw_popups(ui, below),
            _ => {}
        }
        let (mut scroll, page) = (self.scroll, self.page);
        ui.scrolled(below, &mut scroll, |ui, area| match self.page {
            Page::Home => self.draw_home(ui, area),
            Page::Windows => self.draw_windows(ui, area),
            Page::Explorer => self.draw_explorer(ui, area),
            Page::Music => self.draw_music(ui, area),
            Page::Cursors => self.draw_cursors(ui, area),
            Page::Widgets => self.draw_widgets(ui, area),
            _ => self.draw_options(ui, area),
        } + 20.0);
        // A tile on the first page can lead to another one, and that starts at the top.
        if page == self.page {
            self.scroll = scroll;
        }
    }

    fn status(&self) -> (&'static str, Color) {
        if self.is_moving {
            return ("Moving your taskbar…", WAITING);
        }
        if self.could_not_move {
            return ("This version of Windows can't move the taskbar yet. Try Windows Update.", BAD);
        }
        if self.tasks.permission == Permission::Asking {
            return ("Windows is asking for your permission, for Task Manager", WAITING);
        }
        if self.is_changed() {
            return ("Not applied yet", WAITING);
        }
        let either = |state: State| self.state == state || self.folder_state == state;
        if either(State::Working) {
            return ("Working on it…", WAITING);
        }
        if self.has_failed() && !is_supported() {
            return ("GlowUI needs Windows 11, version 22H2 or newer", BAD);
        }
        if either(State::StoppedToBeSafe) {
            return ("Windows Explorer kept restarting, so GlowUI stopped", BAD);
        }
        if self.folder_state == State::Failed {
            return ("Windows didn't let GlowUI change your folders", BAD);
        }
        if self.state == State::Failed {
            return ("Windows didn't let GlowUI change the taskbar", BAD);
        }
        match self.tasks.permission {
            Permission::Missing => return ("Task Manager needs your permission first", WAITING),
            Permission::Declined => return ("Everything is on except Task Manager, because Windows needs a yes for that", WAITING),
            Permission::Failed => return ("Windows didn't let GlowUI change Task Manager", BAD),
            _ => {}
        }
        let on = &self.applied;
        let has_more = !on.widgets.list.is_empty() || on.apps.is_on || on.cursors.set != Default::default();
        if either(State::On) || has_more { ("Your look is on", GOOD) } else { ("Everything is normal", QUIET) }
    }

    /// Nothing changes for real until you click Apply.
    fn draw_footer(&mut self, ui: &mut Ui, area: Rect) {
        ui.paint.fill(area, 0.0, black(0.18));
        ui.paint.fill(rect(area.x, area.y, area.w, 1.0), 0.0, white(0.1));
        let (is_changed, tries_again) = (self.is_changed(), !self.is_changed() && self.has_failed());
        let must_allow = !is_changed && self.needs_permission();
        let name = if must_allow { "Allow" } else if tries_again { "Try again" } else { "Apply" };
        let apply = rect(area.right() - EDGE - 104.0, area.middle() - 17.0, 104.0, 34.0);
        ui.enabled(!self.is_moving && self.tasks.permission != Permission::Asking && (is_changed || tries_again || must_allow), |ui| {
            if ui.main_button(name, apply) {
                self.apply(Some(ui));
            }
        });
        let mut end = apply.x;
        if is_changed && !self.is_moving {
            let wide = ui.button_width("Undo changes");
            let undo = rect(apply.x - 10.0 - wide, apply.y, wide, 34.0);
            if ui.button("Undo changes", undo) {
                self.undo();
            }
            end = undo.x;
        }
        let (words, dot) = self.status();
        ui.state.status = words.to_string();
        ui.paint.dot(area.x + EDGE + 4.0, area.middle(), 8.0, dot);
        ui.paint.text(words, rect(area.x + EDGE + 17.0, area.y, end - area.x - EDGE - 29.0, area.h), NORMAL, Align::Left, TEXT);
    }

    /// Without your permission the switch can't stay on.
    fn forget_task_manager(&mut self) {
        (self.draft.windows.task_manager, self.applied.windows.task_manager) = (false, false);
        let mut settings = self.settings.borrow_mut();
        settings.windows.task_manager = false;
        settings.save();
    }

    /// Everything back to how Windows does it.
    fn use_normal(&mut self) {
        let mut draft = self.applied.clone();
        draft.look.style = Style::Normal;
        draft.corner = Corner { popups: Popups { style: Style::Normal, ..draft.corner.popups }, ..Corner::NORMAL };
        draft.windows.glass = Glass::Normal;
        draft.explorer = Extras { folder_sizes: false, smooth_scrolling: false, round_bars: false, ..draft.explorer };
        draft.apps.is_on = false;
        draft.music.is_on = false;
        draft.cursors.set = Default::default();
        draft.widgets.list.clear();
        draft.wallpaper = self.settings.borrow().wallpaper_before.clone().filter(|p| p.exists());
        self.draft = draft;
    }
}

impl View for MainView {
    fn draw_behind(&mut self, ui: &mut Ui) {
        dark_layer(ui, &self.settings.borrow());
        self.draw_light(ui);
    }

    fn draw(&mut self, ui: &mut Ui) {
        let before = (self.draft.clone(), self.page);
        let side = rect(0.0, 0.0, SIDE, ui.height - FOOTER);
        ui.paint.fill(side, 0.0, black(0.14));
        ui.paint.fill(rect(SIDE, 0.0, 1.0, side.h), 0.0, white(0.07));
        self.draw_title(ui);
        self.draw_search(ui, rect(((ui.width - SEARCH) / 2.0).round(), 10.0, SEARCH, 31.0));
        self.draw_tabs(ui, rect(0.0, TITLE, SIDE, side.h - TITLE));
        self.draw_page(ui, rect(SIDE + EDGE, TITLE, ui.width - SIDE - 2.0 * EDGE, ui.height - TITLE - FOOTER));
        self.draw_footer(ui, rect(0.0, ui.height - FOOTER, ui.width, FOOTER));
        if self.search.is_on() {
            ui.state.status = self.search.status();
        }
        if before != (self.draft.clone(), self.page) {
            ui.again();
        }
    }

    fn uses_glass(&self) -> bool {
        uses_glass(&self.settings.borrow())
    }

    fn every(&self) -> u32 {
        1000
    }

    fn came_to_front(&mut self) {
        // You may have changed your wallpaper, moved the taskbar or plugged in a screen.
        self.look_at_wallpaper();
        self.count_screens();
        self.refresh();
        self.open_apps = apps::open_now();
    }

    fn message(&mut self, message: u32, w: usize, l: isize) {
        let state = || [State::Normal, State::Working, State::On, State::Failed, State::StoppedToBeSafe].into_iter().find(|&s| s as usize == w).unwrap_or(State::Normal);
        match (message, w) {
            (NEWS, 10 | 11) => {
                self.is_moving = false;
                self.could_not_move = w == 10;
                self.applied.place = Place::now();
                self.draft.place = self.applied.place;
            }
            (NEWS, _) => self.state = state(),
            (FOLDER_NEWS, _) => self.folder_state = state(),
            (TASK_NEWS, _) => {
                let permission = Permission::ALL.into_iter().find(|&p| p as usize == w).unwrap_or_default();
                self.tasks = TaskNews { permission, is_free: l & 1 != 0, is_given: l & 2 != 0 };
                if matches!(permission, Permission::Declined | Permission::Failed) {
                    self.forget_task_manager();
                }
            }
            (USE_NORMAL, _) => {
                self.use_normal();
                self.apply(None);
            }
            // A backup only fills in this window. You still have to click Apply.
            (BACKUP, _) => {
                if let Some(backup) = app::current().and_then(|app| app.take_backup()) {
                    let mut draft = Draft { place: self.applied.place, options: self.applied.options, ..Draft::from(&backup) };
                    // Your town and your pictures aren't in there, because you may give the file to someone else.
                    if draft.widgets.town.is_empty() {
                        draft.widgets.town = self.applied.widgets.town.clone();
                    }
                    if draft.widgets.photos.is_empty() {
                        draft.widgets.photos = self.applied.widgets.photos.clone();
                    }
                    self.draft = draft;
                }
            }
            (PICTURES, _) => {
                let Some(mut paths) = app::current().map(|app| app.take_pictures()) else { return };
                match Pictures::ALL.get(w) {
                    Some(Pictures::Wallpaper) => {
                        self.draft.wallpaper = paths.into_iter().next();
                        self.look_at_wallpaper();
                    }
                    Some(Pictures::Widget) => {
                        const MOST: usize = 40;
                        paths.retain(|p| !self.draft.widgets.photos.contains(p));
                        self.draft.widgets.photos.extend(paths);
                        self.draft.widgets.photos.truncate(MOST);
                    }
                    Some(Pictures::Cursor) => {
                        if let Some(path) = paths.first() {
                            self.open_drawing(path);
                        }
                    }
                    None => {}
                }
            }
            (SONG, _) => {}
            #[cfg(feature = "film")]
            (app::OPEN_FOUND, _) => self.open_entry(w),
            _ => {}
        }
    }

    fn closing(&mut self) -> Option<Wish> {
        Some(if self.settings.borrow().keep_running_when_closed { Wish::Hide } else { Wish::Quit })
    }
}
