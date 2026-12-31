//! GlowUI's own small set of windows, buttons and sliders.
//!
//! A window is drawn by running one function from top to bottom. Every control in it draws itself, looks at what the
//! mouse and keyboard just did, and answers right away. So there's nothing to keep in step with the screen.

pub mod paint;
pub mod reader;
pub mod widgets;
pub mod window;

use paint::{Painter, Rect, rect};
use std::{collections::HashMap, time::Instant};

/// A name for a control, so it's the same one the next time the window is drawn.
pub type Id = u64;

pub const fn id(name: &str) -> Id {
    let (bytes, mut hash, mut i) = (name.as_bytes(), 0xcbf29ce484222325_u64, 0);
    while i < bytes.len() {
        hash = (hash ^ bytes[i] as u64).wrapping_mul(0x100000001b3);
        i += 1;
    }
    hash | 1
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Tab,
    Enter,
    Space,
    Escape,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Backspace,
    Delete,
    /// Control and a letter
    Command(char),
}

/// One thing the mouse or keyboard did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Move(f32, f32),
    Leave,
    Press(f32, f32),
    Release(f32, f32),
    Wheel(f32),
    Key(Key, bool),
    Letter(char),
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Pointer {
    #[default]
    Arrow,
    Hand,
    Cross,
    Letters,
    /// Hidden, because something else is drawn there
    None,
}

/// What a control is to someone who uses a screen reader.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Role {
    Button,
    Choice,
    Check,
    Slider,
    Box,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub id: Id,
    /// The row it's in, for one of a few choices
    pub group: Id,
    pub role: Role,
    pub name: String,
    pub value: String,
    pub is_on: bool,
    pub is_enabled: bool,
    pub area: Rect,
    /// The least and most, for sliders
    pub range: Option<(f64, f64)>,
}

/// Something that search wants to show you
pub struct Wanted {
    /// More than one with a | between them. The first one that's there is it.
    names: &'static str,
    pub found: Option<Found>,
}

pub struct Found {
    /// 0 is best
    score: usize,
    /// All of it, even if it's scrolled away
    pub area: Rect,
    pub id: Id,
}

impl Wanted {
    pub fn new(names: &'static str) -> Self {
        Self { names, found: None }
    }
}

/// What a window remembers between one drawing and the next.
#[derive(Default)]
pub struct State {
    mouse: Option<(f32, f32)>,
    event: Option<Event>,
    /// The control that has the mouse, from pressing the button until letting go
    active: Id,
    focus: Id,
    shows_focus: bool,
    order: Vec<Id>,
    moving: HashMap<Id, f32>,
    pub is_moving: bool,
    pub needs_another: bool,
    pub pointer: Pointer,
    pub editor: widgets::Editor,
    /// Places in the title bar where the mouse should work instead of moving the window
    pub busy_places: Vec<Rect>,
    pub nodes: Vec<Node>,
    /// While this is set, the controls that are drawn say if they're the one (see `Ui::notice`).
    pub wanted: Option<Wanted>,
    /// Things that have to wait until the window is done drawing
    pub wishes: Vec<crate::app::Wish>,
    /// A screen reader asked for this control to be clicked
    pub asked: Id,
    /// Or for this slider to move
    pub asked_value: Option<(Id, f64)>,
    /// For screen readers: what's going on right now
    pub status: String,
    last: Option<Instant>,
    /// For tests and videos: how much time passed, instead of the real clock
    pub step: Option<f32>,
    /// Windows is set to show fewer animations
    pub is_calm: bool,
    pub is_maximized: bool,
    pub is_in_front: bool,
    tip: Option<(Id, f32)>,
    turned: f32,
    /// Something behind the page moves all the time, see `Ui::drift`
    pub drifts: bool,
    /// The button that light runs over every few seconds
    shines_on: Option<Rect>,
    /// The page without what's behind it, for as long as only that moves
    pub page: Option<paint::Picture>,
}

impl State {
    pub fn has_mouse_down(&self) -> bool {
        self.active != 0
    }

    pub fn focus(&self) -> Id {
        self.focus
    }

    pub fn set_focus(&mut self, id: Id) {
        (self.focus, self.shows_focus) = (id, true);
    }
}

/// Used while drawing a window once.
pub struct Ui<'a> {
    pub paint: &'a Painter,
    pub state: &'a mut State,
    pub width: f32,
    pub height: f32,
    seconds: f32,
    clip: Vec<Rect>,
    enabled: bool,
    tip: Option<(Id, Rect, &'static str)>,
}

pub struct Response {
    pub is_over: bool,
    pub is_down: bool,
    pub is_clicked: bool,
    pub has_focus: bool,
}

impl<'a> Ui<'a> {
    pub fn new(paint: &'a Painter, state: &'a mut State, event: Option<Event>, width: f32, height: f32) -> Self {
        let now = Instant::now();
        let passed = state.last.map_or(0.0, |last| (now - last).as_secs_f32());
        // Nothing moved for a while, so the clock starts again with the first frame.
        let seconds = state.step.unwrap_or(if state.is_moving { passed.min(0.1) } else { 0.016 });
        state.last = Some(now);
        state.turned = (state.turned + seconds) % 3600.0;
        state.event = event;
        (state.is_moving, state.drifts, state.shines_on, state.page) = (false, false, None, None);
        state.needs_another = event.is_some_and(|e| !matches!(e, Event::Move(..))) || state.asked != 0 || state.asked_value.is_some();
        state.pointer = Pointer::Arrow;
        state.busy_places.clear();
        state.nodes.clear();
        match event {
            Some(Event::Move(x, y) | Event::Press(x, y) | Event::Release(x, y)) => state.mouse = Some((x, y)),
            Some(Event::Leave) => state.mouse = None,
            _ => {}
        }
        if matches!(event, Some(Event::Press(..))) {
            state.shows_focus = false;
        }
        if let Some(Event::Key(Key::Tab, back)) = event {
            let count = state.order.len();
            if count > 0 {
                let at = state.order.iter().position(|&i| i == state.focus);
                let next = match (at, back) {
                    (None, false) => 0,
                    (None, true) => count - 1,
                    (Some(at), false) => (at + 1) % count,
                    (Some(at), true) => (at + count - 1) % count,
                };
                state.focus = state.order[next];
                state.shows_focus = true;
            }
        }
        state.order.clear();
        Self { paint, state, width, height, seconds, clip: vec![rect(0.0, 0.0, width, height)], enabled: true, tip: None }
    }

    /// For when nothing but the background moves. The page itself stays as it was.
    pub fn behind(paint: &'a Painter, state: &'a mut State, width: f32, height: f32) -> Self {
        let now = Instant::now();
        let passed = state.last.map_or(0.0, |last| (now - last).as_secs_f32());
        let seconds = state.step.unwrap_or(passed.min(0.1));
        state.last = Some(now);
        state.turned = (state.turned + seconds) % 3600.0;
        Self { paint, state, width, height, seconds, clip: vec![rect(0.0, 0.0, width, height)], enabled: true, tip: None }
    }

    /// Every few seconds light runs over the main button.
    pub fn draw_shine(&self) {
        let Some(area) = self.state.shines_on else { return };
        let at = self.turned(3.2) * 3.4;
        if at < 1.4 {
            let band = |x: f32, a: f32| (x.clamp(0.0, 1.0), paint::white(a));
            self.paint.fill(area, 7.0, paint::Ink::corner_to_corner(area, &[band(at - 0.4, 0.0), band(at - 0.2, 0.38), band(at, 0.0)]));
        }
    }

    /// Lets light run over this button.
    pub fn shine_on(&mut self, area: Rect) {
        if self.state.is_in_front && !self.state.is_calm {
            (self.state.shines_on, self.state.drifts) = (Some(area), true);
        }
    }

    /// Call this after everything is drawn.
    pub fn finish(self) {
        self.draw_shine();
        self.finish_page();
    }

    /// The same without the light on the main button
    pub fn finish_page(mut self) {
        self.draw_tip();
        self.state.asked = 0;
        self.state.asked_value = None;
        if matches!(self.state.event, Some(Event::Release(..))) {
            self.state.active = 0;
        }
        self.state.event = None;
    }

    /// Something changed that was drawn already, so draw it all once more.
    pub fn again(&mut self) {
        self.state.needs_another = true;
    }

    pub fn wish(&mut self, wish: crate::app::Wish) {
        self.state.wishes.push(wish);
    }

    pub fn event(&self) -> Option<Event> {
        self.state.event
    }

    /// A key that was just pressed, if this control has the keyboard.
    pub fn key(&self, id: Id) -> Option<Key> {
        match self.state.event {
            Some(Event::Key(key, _)) if self.state.focus == id && self.enabled => Some(key),
            _ => None,
        }
    }

    /// Enter was pressed while no control has the keyboard.
    pub fn is_entered(&self) -> bool {
        self.state.focus == 0 && matches!(self.state.event, Some(Event::Key(Key::Enter, _)))
    }

    pub fn focus(&mut self, id: Id) {
        self.state.focus = id;
    }

    pub fn mouse(&self) -> (f32, f32) {
        self.state.mouse.unwrap_or((-1e6, -1e6))
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Everything drawn in here is grayed out and can't be clicked, unless `enabled` is true.
    pub fn enabled(&mut self, enabled: bool, draw: impl FnOnce(&mut Self)) {
        let before = self.enabled;
        self.enabled &= enabled;
        draw(self);
        self.enabled = before;
    }

    /// How see-through a control should be: less if it can't be used.
    pub fn strength(&self) -> f32 {
        if self.enabled { 1.0 } else { 0.36 }
    }

    /// Lets a control react to the mouse and keyboard.
    pub fn touch(&mut self, id: Id, area: Rect, pointer: Pointer) -> Response {
        let is_under = self.state.mouse.is_some_and(|m| area.has(m) && self.clip.iter().all(|c| c.has(m)));
        let is_free = self.state.active == 0 || self.state.active == id;
        let is_over = self.enabled && is_under && is_free;
        let mut is_clicked = false;
        if self.enabled {
            // Here the mouse should work, instead of moving the window.
            self.state.busy_places.push(self.clip.iter().fold(area, |a, c| a.overlap(c)));
            self.state.order.push(id);
            match self.state.event {
                Some(Event::Press(..)) if is_over => {
                    self.state.active = id;
                    self.state.focus = id;
                }
                Some(Event::Release(..)) if self.state.active == id => is_clicked = is_under,
                Some(Event::Key(Key::Enter | Key::Space, _)) if self.state.focus == id => is_clicked = true,
                _ => {}
            }
            is_clicked |= self.state.asked == id;
        }
        if is_over {
            self.state.pointer = pointer;
        }
        Response {
            is_over,
            is_down: self.state.active == id && self.enabled,
            is_clicked,
            has_focus: self.state.focus == id && self.state.shows_focus && self.enabled,
        }
    }

    /// Keeps a control off the Tab key's list. Call it right after `touch`.
    pub fn skip_with_tab(&mut self) {
        self.state.order.pop();
    }

    /// Every control and every heading passes by here, in case it's the one that search wants to show.
    pub fn notice(&mut self, id: Id, name: &str, area: Rect) {
        let Some(wanted) = &mut self.state.wanted else { return };
        let Some(at) = wanted.names.split('|').position(|n| n == name) else { return };
        // A heading can have the same name as the control below it, and has no id.
        let score = at * 2 + (id == 0) as usize;
        if wanted.found.as_ref().is_none_or(|found| score < found.score) {
            wanted.found = Some(Found { score, area, id });
        }
    }

    /// Tells screen readers about a control.
    pub fn describe(&mut self, id: Id, role: Role, name: &str, area: Rect, value: String, is_on: bool) {
        self.notice(id, name, area);
        let area = self.clip.iter().fold(area, |a, c| a.overlap(c));
        self.state.nodes.push(Node { id, group: 0, role, name: name.to_string(), value, is_on, is_enabled: self.enabled, area, range: None });
    }

    /// Moves a number smoothly to where it should be. A higher speed gets there sooner.
    pub fn glide(&mut self, id: Id, to: f32, speed: f32) -> f32 {
        let is_calm = self.state.is_calm;
        let value = self.state.moving.entry(id).or_insert(to);
        if (*value - to).abs() < 0.002 || is_calm {
            *value = to;
        } else {
            *value += (to - *value) * (1.0 - (-self.seconds * speed).exp());
            self.state.is_moving = true;
        }
        *value
    }

    /// Puts a number that glides somewhere else, so it moves from there.
    pub fn start(&mut self, id: Id, from: f32) {
        self.state.moving.insert(id, from);
    }

    /// Where `turn` is now, without going on
    pub fn turned(&self, seconds: f32) -> f32 {
        (self.state.turned / seconds).fract()
    }

    /// Goes from 0 to 1 again and again, once every `seconds`.
    pub fn turn(&mut self, seconds: f32) -> f32 {
        self.state.is_moving = true;
        self.turned(seconds)
    }

    /// Like `turn`, for something behind the page. It costs much less, because the page isn't drawn again.
    pub fn drift(&mut self, seconds: f32) -> f32 {
        self.state.drifts = true;
        self.turned(seconds)
    }

    pub fn seconds(&self) -> f32 {
        self.seconds
    }

    pub fn keep_moving(&mut self) {
        self.state.is_moving = true;
    }

    /// Only draws, and only reacts, inside an area.
    pub fn inside(&mut self, area: Rect, draw: impl FnOnce(&mut Self)) {
        use windows::Win32::Graphics::Direct2D::{Common::D2D_RECT_F, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE};
        let edges = D2D_RECT_F { left: area.x, top: area.y, right: area.right(), bottom: area.bottom() };
        unsafe { self.paint.dc.PushAxisAlignedClip(&edges, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
        self.clip.push(area);
        draw(self);
        self.clip.pop();
        unsafe { self.paint.dc.PopAxisAlignedClip() };
    }

    /// Shows a few words next to a control when the mouse stays on it.
    pub fn tip(&mut self, id: Id, area: Rect, words: &'static str, response: &Response) {
        if response.is_over && !response.is_down {
            self.tip = Some((id, area, words));
        }
    }

    fn draw_tip(&mut self) {
        let Some((id, area, words)) = self.tip else {
            self.state.tip = None;
            return;
        };
        let waited = match self.state.tip {
            Some((same, waited)) if same == id => waited + self.seconds,
            _ => 0.0,
        };
        self.state.tip = Some((id, waited));
        if waited < 0.55 {
            self.keep_moving();
            return;
        }
        let font = paint::Font::new(12.0);
        let (w, h) = self.paint.measure(words, font);
        let (w, h) = (w + 18.0, h + 10.0);
        let x = (area.x + area.w / 2.0 - w / 2.0).clamp(6.0, self.width - w - 6.0);
        let y = if area.bottom() + 6.0 + h < self.height { area.bottom() + 6.0 } else { area.y - 6.0 - h };
        let bubble = rect(x, y, w, h);
        self.paint.shadow(bubble, 6.0);
        self.paint.fill(bubble, 6.0, paint::rgb(0x232833));
        self.paint.outline(bubble, 6.0, 1.0, paint::white(0.12));
        self.paint.text(words, bubble, font, paint::Align::Center, widgets::TEXT);
    }
}
