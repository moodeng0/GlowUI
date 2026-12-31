//! The controls, in the style of all Glowware apps.

use super::{Event, Id, Key, Pointer, Role, Ui, id, paint::*};
use windows::core::BOOL;

pub const TEXT: Color = rgb(0xF1F4FA);
pub const SOFT: Color = rgb(0xA3ABBB);
pub const HAIRLINE: Color = white(0.15);
pub const CONTROL: Color = white(0.11);
pub const CONTROL_OVER: Color = white(0.18);
/// The logo's colors
pub const ACCENT: [(f32, Color); 3] = [(0.0, rgb(0x5CF0FF)), (0.5, rgb(0x2FA8FF)), (1.0, rgb(0x4B5BFF))];

pub const NORMAL: Font = Font::new(13.0);
pub const STRONG: Font = Font::semibold(13.0);
pub const HEADING: Font = Font::semibold(15.0);
pub const TITLE_FONT: Font = Font::semibold(18.0);
pub const PAGE_FONT: Font = Font::semibold(26.0);
pub const SMALL: Font = Font::new(12.0);
/// Where things lie on, such as a row with a switch
pub const PLATE: Color = white(0.055);
pub const PLATE_OVER: Color = white(0.085);

impl Ui<'_> {
    pub fn focus_ring(&self, area: Rect, corner: f32) {
        self.paint.outline(area.inset(-4.0), corner + 4.0, 2.0, white(1.0));
    }

    pub fn label(&self, words: &str, area: Rect, color: Color) {
        self.paint.text(words, area, NORMAL, Align::Left, color.with(color.a * self.strength()));
    }

    /// The name of a part of the window, with a thin line after it.
    pub fn heading(&mut self, words: &str, hint: &str, x: f32, y: f32, width: f32) {
        let (mut used, height) = self.paint.measure(words, HEADING);
        self.notice(0, words, rect(x, y, width, height));
        self.paint.text(words, rect(x, y, width, height), HEADING, Align::Left, TEXT);
        if !hint.is_empty() {
            let (wide, _) = self.paint.measure(hint, NORMAL);
            self.paint.text(hint, rect(x + used + 10.0, y + 1.0, width, height), NORMAL, Align::Left, SOFT);
            used += 10.0 + wide;
        }
        let start = x + used + 12.0;
        if start < x + width {
            self.paint.fill(rect(start, (y + height / 2.0).round(), x + width - start, 1.0), 0.0, HAIRLINE);
        }
    }

    pub fn button_width(&self, words: &str) -> f32 {
        self.paint.measure(words, NORMAL).0.ceil() + 32.0
    }

    pub fn button(&mut self, name: &str, area: Rect) -> bool {
        let me = id(name);
        let touch = self.touch(me, area, Pointer::Arrow);
        self.describe(me, Role::Button, name, area, String::new(), false);
        let over = self.glide(me ^ 2, touch.is_over as u8 as f32, 22.0);
        let press = self.glide(me ^ 4, if touch.is_down { 0.965 } else { 1.0 }, 26.0);
        let (paint, strength) = (self.paint, self.strength());
        paint.turned(0.0, press, (area.x + area.w / 2.0, area.middle()), || {
            paint.fill(area, 6.0, white(CONTROL.a + (CONTROL_OVER.a - CONTROL.a) * over));
            paint.text(name, area, NORMAL, Align::Center, TEXT.with(strength));
        });
        if touch.has_focus {
            self.focus_ring(area, 6.0);
        }
        touch.is_clicked
    }

    /// The one bright button in a window.
    pub fn main_button(&mut self, name: &str, area: Rect) -> bool {
        let me = id("main button");
        let touch = self.touch(me, area, Pointer::Arrow);
        self.describe(me, Role::Button, name, area, String::new(), false);
        let light = self.glide(me ^ 2, if touch.is_down || !touch.is_over { 0.0 } else { 0.22 }, 22.0);
        if self.is_enabled() {
            let faded = if touch.is_down { 0.8 } else { 1.0 };
            self.paint.fill(area, 7.0, Ink::corner_to_corner(area, &ACCENT.map(|(at, c)| (at, c.with(faded)))));
            self.paint.fill(area, 7.0, white(light));
            self.shine_on(area);
            self.paint.text(name, area, STRONG, Align::Center, rgb(0x08101C));
        } else {
            self.paint.fill(area, 7.0, CONTROL);
            self.paint.text(name, area, STRONG, Align::Center, TEXT.with(0.5));
        }
        if touch.has_focus {
            self.focus_ring(area, 7.0);
        }
        touch.is_clicked
    }

    /// Minimize, maximize, close and settings.
    pub fn window_button(&mut self, name: &'static str, area: Rect, draw: impl FnOnce(&Painter, Rect, Color)) -> bool {
        let me = id(name);
        let touch = self.touch(me, area, Pointer::Arrow);
        self.skip_with_tab();
        self.describe(me, Role::Button, name, area, String::new(), false);
        self.state.busy_places.push(area);
        if touch.is_over {
            self.paint.fill(area, 0.0, CONTROL_OVER);
        }
        draw(self.paint, area, TEXT.with(self.strength()));
        self.tip(me, area, name, &touch);
        touch.is_clicked
    }

    pub fn icon_button(&mut self, name: &'static str, area: Rect, icon: &str) -> bool {
        self.window_button(name, area, |paint, area, color| paint.text(icon, area, Font::icons(10.0), Align::Center, color))
    }

    /// A row with two or more choices, such as Glass / Solid. Returns the one that was just picked.
    pub fn choices(&mut self, name: &str, area: Rect, words: &[&str], chosen: usize) -> Option<usize> {
        let group = id(name);
        self.notice(group, name, area);
        self.paint.fill(area, 7.0, black(0.25 * self.strength()));
        let inner = area.inset(2.0);
        let wide = inner.w / words.len() as f32;
        let mut picked = None;

        // The arrow keys move between the choices, so Tab only stops here once.
        let count = words.len();
        picked = match self.key(group) {
            Some(Key::Left | Key::Up) => Some((chosen + count - 1) % count),
            Some(Key::Right | Key::Down) => Some((chosen + 1) % count),
            _ => picked,
        };
        let slide = self.glide(group ^ 4, chosen as f32, 26.0);
        self.paint.fill(rect(inner.x + slide * wide, inner.y, wide, inner.h), 5.0, white(0.18 * self.strength()));
        let mut has_focus = false;
        for (i, word) in words.iter().enumerate() {
            let place = rect(inner.x + i as f32 * wide, inner.y, wide, inner.h);
            let me = group.wrapping_add(16 * (i as u64 + 1));
            let touch = self.touch(me, place, Pointer::Hand);
            self.skip_with_tab();
            if touch.is_down {
                self.focus(group);
            }
            if touch.is_clicked && i != chosen {
                picked = Some(i);
            }
            self.describe(me, Role::Choice, &format!("{name}: {word}"), place, String::new(), i == chosen);
            if let Some(node) = self.state.nodes.last_mut() {
                node.group = group;
            }
            let color = if i == chosen || touch.is_over { TEXT } else { SOFT };
            self.paint.text(word, place, if i == chosen { STRONG } else { NORMAL }, Align::Center, color.with(self.strength()));
            has_focus |= i == chosen;
        }
        let touch = self.touch(group, rect(0.0, 0.0, 0.0, 0.0), Pointer::Arrow);
        if has_focus && touch.has_focus {
            self.focus_ring(area, 7.0);
        }
        picked
    }

    pub fn choices_width(&self, words: &[&str]) -> f32 {
        let widest = words.iter().map(|w| self.paint.measure(w, STRONG).0).fold(0.0, f32::max);
        (widest.ceil() + 26.0) * words.len() as f32 + 4.0
    }

    /// A white knob on a thin line. You can grab it anywhere. Returns true if the value changed.
    pub fn slider(&mut self, name: &str, area: Rect, value: &mut f64, (least, most): (f64, f64), step: f64) -> bool {
        const KNOB: f32 = 14.0;
        let me = id(name);
        let touch = self.touch(me, area, Pointer::Hand);
        let before = *value;
        // Screen readers talk about parts of a hundred.
        let shown = if most <= 1.0 { 100.0 } else { 1.0 };
        if let Some((_, asked)) = self.state.asked_value.filter(|(id, _)| *id == me && self.is_enabled()) {
            *value = asked / shown;
        }
        if touch.is_down {
            let amount = ((self.mouse().0 - area.x - KNOB / 2.0) / (area.w - KNOB).max(1.0)).clamp(0.0, 1.0);
            *value = least + amount as f64 * (most - least);
        }
        match self.key(me) {
            Some(Key::Left | Key::Down) => *value -= step,
            Some(Key::Right | Key::Up) => *value += step,
            Some(Key::PageDown) => *value -= step * 5.0,
            Some(Key::PageUp) => *value += step * 5.0,
            Some(Key::Home) => *value = least,
            Some(Key::End) => *value = most,
            _ => {}
        }
        *value = value.clamp(least, most);
        self.describe(me, Role::Slider, name, area, format!("{:.0}", *value * shown), false);
        if let Some(node) = self.state.nodes.last_mut() {
            node.range = Some((least * shown, most * shown));
        }

        let amount = ((*value - least) / (most - least)) as f32;
        let (y, strength) = (area.middle(), self.strength());
        let knob = area.x + KNOB / 2.0 + amount * (area.w - KNOB);
        self.paint.fill(rect(area.x, y - 2.0, area.w, 4.0), 2.0, white(0.3 * strength));
        self.paint.fill(rect(area.x, y - 2.0, knob - area.x, 4.0), 2.0, TEXT.with(strength));
        let size = self.glide(me ^ 2, if touch.is_down { 16.0 } else { KNOB }, 24.0);
        self.paint.dot(knob, y, size, if self.is_enabled() { TEXT } else { rgb(0x5F6675) });
        if touch.has_focus {
            self.focus_ring(area.inset_by(-2.0, 2.0), 6.0);
        }
        (*value - before).abs() > f64::EPSILON
    }

    /// Returns true if it was just switched.
    pub fn check(&mut self, words: &str, x: f32, y: f32, is_on: &mut bool) -> bool {
        let me = id(words);
        let (wide, _) = self.paint.measure(words, NORMAL);
        let area = rect(x, y, wide.ceil() + 27.0, 20.0);
        let touch = self.touch(me, area, Pointer::Hand);
        if touch.is_clicked {
            *is_on = !*is_on;
        }
        self.describe(me, Role::Check, words, area, String::new(), *is_on);
        let (strength, square) = (self.strength(), rect(x, y + 2.0, 16.0, 16.0));
        let fill = self.glide(me ^ 2, *is_on as u8 as f32, 26.0);
        self.paint.outline(square, 4.0, 1.2, if touch.is_over || *is_on { TEXT.with(strength) } else { SOFT.with(strength) });
        if fill > 0.0 {
            self.paint.fill(square, 4.0, TEXT.with(strength * fill));
            let at = |dx: f32, dy: f32| (square.x + dx + 1.2, square.y + dy + 1.2);
            self.paint.line(&[at(3.2, 6.8), at(5.8, 9.4), at(10.4, 4.2)], 1.8, rgb(0x10131A).with(fill));
        }
        self.paint.text(words, rect(x + 25.0, y, wide + 4.0, 20.0), NORMAL, Align::Left, TEXT.with(strength));
        if touch.has_focus {
            self.focus_ring(area, 6.0);
        }
        touch.is_clicked
    }

    /// A choice with a picture on it. `draw` gets the place for the picture.
    pub fn picture_choice(&mut self, name: &str, area: Rect, is_chosen: bool, draw: impl FnOnce(&mut Self, Rect)) -> bool {
        let me = id(name);
        let touch = self.touch(me, area, Pointer::Hand);
        self.describe(me, Role::Choice, name, area, String::new(), is_chosen);
        let picture = area.inset(3.0);
        draw(self, picture);
        let label = rect(picture.x + 7.0, picture.bottom() - 21.0, picture.w - 12.0, 18.0);
        self.paint.text(name, label, Font::semibold(12.0), Align::Left, TEXT.with(self.strength()));

        let over = self.glide(me ^ 2, (touch.is_over && !is_chosen) as u8 as f32, 20.0);
        let chosen = self.glide(me ^ 4, is_chosen as u8 as f32, 20.0);
        if over > 0.0 {
            self.paint.outline(area, 10.0, 2.0, white(0.4 * over));
        }
        if chosen > 0.0 {
            self.paint.outline(area, 10.0, 2.0, Ink::corner_to_corner(area, &ACCENT.map(|(at, c)| (at, c.with(chosen)))));
        }
        if touch.has_focus {
            self.focus_ring(area, 10.0);
        }
        touch.is_clicked && !is_chosen
    }
}

impl Scroll {
    pub fn now(&self) -> f32 {
        self.now
    }

    /// Glides to a part of it, if you can't see all of that already. `part` counts from the very top.
    pub fn show(&mut self, view: Rect, part: Rect) {
        const AROUND: f32 = 16.0;
        if part.y - AROUND < self.to || part.bottom() + AROUND > self.to + view.h {
            self.to = part.middle() - view.h / 2.0;
        }
    }
}

/// How far something is scrolled down.
#[derive(Clone, Copy, Default)]
pub struct Scroll {
    to: f32,
    /// Where it is while it glides there
    now: f32,
    /// How tall everything in it was the last time
    height: f32,
}

impl Ui<'_> {
    fn draw_switch(&mut self, me: Id, place: Rect, is_on: bool, is_over: bool) {
        let (strength, on) = (self.strength(), self.glide(me ^ 2, is_on as u8 as f32, 22.0));
        if on < 1.0 {
            self.paint.fill(place, 10.0, black(0.25 * strength * (1.0 - on)));
            self.paint.outline(place, 10.0, 1.2, (if is_over { TEXT } else { SOFT }).with(strength * (1.0 - on)));
        }
        if on > 0.0 {
            self.paint.fill(place, 10.0, Ink::corner_to_corner(place, &ACCENT.map(|(at, c)| (at, c.with(on * strength)))));
        }
        let size = self.glide(me ^ 4, if is_over { 14.0 } else { 12.0 }, 24.0);
        let knob = if is_on { rgb(0x08101C) } else { SOFT };
        self.paint.dot(place.x + 10.0 + on * 20.0, place.middle(), size, knob.with(strength));
    }

    /// The plate a row lies on, with its icon and words. Returns the place that's left on the right.
    fn plate(&mut self, area: Rect, icon: &str, name: &str, words: &str, is_over: bool, room: f32) -> Rect {
        let strength = self.strength();
        self.paint.fill(area, 8.0, if is_over { PLATE_OVER } else { PLATE });
        let mut x = area.x + 16.0;
        if !icon.is_empty() {
            self.paint.text(icon, rect(x, area.y, 22.0, area.h), Font::icons(17.0), Align::Center, TEXT.with(strength));
            x += 36.0;
        }
        let wide = area.right() - 16.0 - room - x;
        if words.is_empty() {
            self.paint.text(name, rect(x, area.y, wide, area.h), NORMAL, Align::Left, TEXT.with(strength));
        } else {
            self.paint.text(name, rect(x, area.middle() - 18.0, wide, 18.0), NORMAL, Align::Left, TEXT.with(strength));
            self.paint.text(words, rect(x, area.middle() + 1.0, wide, 16.0), SMALL, Align::Left, SOFT.with(strength));
        }
        rect(area.right() - 16.0 - room, area.y, room, area.h)
    }

    /// A row with something of its own on the right side, `room` wide.
    pub fn row(&mut self, area: Rect, icon: &str, name: &str, words: &str, room: f32) -> Rect {
        self.notice(0, name, area);
        self.plate(area, icon, name, words, false, room)
    }

    /// A row with a switch. You can click it anywhere.
    pub fn switch_row(&mut self, area: Rect, icon: &str, name: &str, words: &str, is_on: &mut bool) -> bool {
        let me = id(name) ^ id("switch");
        let touch = self.touch(me, area, Pointer::Hand);
        if touch.is_clicked {
            *is_on = !*is_on;
        }
        self.describe(me, Role::Check, name, area, words.to_string(), *is_on);
        let place = self.plate(area, icon, name, words, touch.is_over, 44.0);
        self.draw_switch(me, rect(place.right() - 40.0, place.middle() - 10.0, 40.0, 20.0), *is_on, touch.is_over);
        if touch.has_focus {
            self.focus_ring(area, 8.0);
        }
        touch.is_clicked
    }

    /// Something that search found. Two of them can have the same name, so each has a number.
    pub fn found_row(&mut self, number: usize, area: Rect, icon: &str, name: &str, words: &str, is_lit: bool) -> bool {
        let me = id("found").wrapping_add(number as u64 * 16);
        let touch = self.touch(me, area, Pointer::Hand);
        self.describe(me, Role::Button, name, area, words.to_string(), is_lit);
        let place = self.plate(area, icon, name, words, touch.is_over || is_lit, 40.0);
        self.paint.text("\u{E76C}", place, Font::icons(11.0), Align::Right, SOFT);
        let lit = self.glide(me ^ 2, is_lit as u8 as f32, 24.0);
        if lit > 0.0 {
            self.paint.outline(area, 8.0, 1.3, Ink::corner_to_corner(area, &ACCENT.map(|(at, c)| (at, c.with(0.8 * lit)))));
        }
        if touch.has_focus {
            self.focus_ring(area, 8.0);
        }
        touch.is_clicked
    }

    /// A row that leads somewhere else.
    pub fn link_row(&mut self, area: Rect, icon: &str, name: &str, words: &str, dot: Option<Color>) -> bool {
        let me = id(name) ^ id("link");
        let touch = self.touch(me, area, Pointer::Hand);
        self.describe(me, Role::Button, name, area, words.to_string(), false);
        let place = self.plate(area, icon, name, words, touch.is_over, 40.0);
        if let Some(dot) = dot {
            self.paint.dot(place.x + 8.0, place.middle(), 7.0, dot);
        }
        self.paint.text("\u{E76C}", place, Font::icons(11.0), Align::Right, SOFT);
        if touch.has_focus {
            self.focus_ring(area, 8.0);
        }
        touch.is_clicked
    }

    /// One of the parts of the window, on the left side.
    pub fn side_tab(&mut self, name: &str, icon: &str, area: Rect, is_chosen: bool) -> bool {
        let me = id(name) ^ id("tab");
        let touch = self.touch(me, area, Pointer::Hand);
        self.describe(me, Role::Choice, name, area, String::new(), is_chosen);
        let over = self.glide(me ^ 2, touch.is_over as u8 as f32, 22.0);
        let chosen = self.glide(me ^ 4, is_chosen as u8 as f32, 18.0);
        self.paint.fill(area, 6.0, white(0.04 * over + 0.065 * chosen));
        let color = if is_chosen || touch.is_over { TEXT } else { rgb(0xC9CFDB) };
        // The icon gets a little bigger under the mouse.
        let place = rect(area.x + 14.0, area.y, 20.0, area.h);
        let press = self.glide(me ^ 8, if touch.is_down { 0.9 } else { 1.0 + 0.12 * touch.is_over as u8 as f32 }, 18.0);
        self.paint.turned(0.0, press, (place.x + 10.0, place.middle()), || self.paint.text(icon, place, Font::icons(16.0), Align::Center, color));
        self.paint.text(name, rect(area.x + 46.0, area.y, area.w - 50.0, area.h), if is_chosen { STRONG } else { NORMAL }, Align::Left, color);
        if touch.has_focus {
            self.paint.outline(area.inset(-1.0), 7.0, 2.0, white(1.0));
        }
        touch.is_clicked && !is_chosen
    }

    /// A choice with a picture, its name and a few words. `draw` gets the place for the picture.
    pub fn card(&mut self, name: &str, words: &str, area: Rect, is_chosen: bool, draw: impl FnOnce(&mut Self, Rect)) -> bool {
        self.any_card(name, words, area, is_chosen, Role::Choice, draw) && !is_chosen
    }

    /// The same, but you can pick as many of them as you like.
    pub fn pick_card(&mut self, name: &str, words: &str, area: Rect, is_on: &mut bool, draw: impl FnOnce(&mut Self, Rect)) -> bool {
        let is_clicked = self.any_card(name, words, area, *is_on, Role::Check, draw);
        *is_on ^= is_clicked;
        is_clicked
    }

    fn any_card(&mut self, name: &str, words: &str, area: Rect, is_chosen: bool, role: Role, draw: impl FnOnce(&mut Self, Rect)) -> bool {
        let me = id(name) ^ id("card");
        let touch = self.touch(me, area, Pointer::Hand);
        self.describe(me, role, name, area, words.to_string(), is_chosen);
        let strength = self.strength();
        let over = self.glide(me ^ 2, touch.is_over as u8 as f32, 20.0);
        let chosen = self.glide(me ^ 4, is_chosen as u8 as f32, 18.0);
        // It comes a little closer under the mouse, and goes back when you press it.
        let zoom = self.glide(me ^ 8, if touch.is_down { 0.985 } else { 1.0 + 0.012 * touch.is_over as u8 as f32 }, 16.0);
        let paint = self.paint;
        if over > 0.01 {
            paint.inside(area.inset(-14.0), 0.01, 0.55 * over, || paint.shadow(area, 8.0));
        }
        paint.turned(0.0, zoom, (area.x + area.w / 2.0, area.middle()), || self.card_face(name, words, area, over, chosen, strength, draw));
        if touch.has_focus {
            self.focus_ring(area, 8.0);
        }
        touch.is_clicked
    }

    fn card_face(&mut self, name: &str, words: &str, area: Rect, over: f32, chosen: f32, strength: f32, draw: impl FnOnce(&mut Self, Rect)) {
        const WORDS: f32 = 50.0;
        self.paint.fill(area, 8.0, white(0.055 + 0.03 * over + 0.03 * chosen));
        if chosen > 0.0 {
            self.paint.outline(area, 8.0, 1.2, Ink::corner_to_corner(area, &ACCENT.map(|(at, c)| (at, c.with(0.55 * chosen)))));
        }
        let words_height = if words.is_empty() { 32.0 } else { WORDS };
        draw(self, rect(area.x + 12.0, area.y + 12.0, area.w - 24.0, area.h - 12.0 - words_height - 4.0));
        if chosen > 0.0 {
            let tall = (area.h - 20.0) * chosen;
            let bar = rect(area.x, area.middle() - tall / 2.0, 3.0, tall);
            self.paint.fill(bar, 1.5, Ink::down(bar, &ACCENT));
            let (x, y) = (area.right() - 26.0, area.bottom() - words_height / 2.0 - 4.0);
            self.paint.turned(0.0, 0.5 + 0.5 * chosen, (x + 6.0, y), || self.paint.line(&[(x, y), (x + 4.0, y + 4.0), (x + 12.0, y - 5.0)], 1.8, TEXT.with(chosen * strength)));
        }
        let top = area.bottom() - words_height;
        let wide = area.w - 28.0 - 16.0;
        if words.is_empty() {
            self.paint.text(name, rect(area.x + 14.0, top, wide, 24.0), STRONG, Align::Left, TEXT.with(strength));
        } else {
            self.paint.text(name, rect(area.x + 14.0, top + 2.0, wide, 18.0), STRONG, Align::Left, TEXT.with(strength));
            self.paint.text(words, rect(area.x + 14.0, top + 21.0, wide, 16.0), SMALL, Align::Left, SOFT.with(strength));
        }
    }

    /// Something that can be taller than its place. `draw` gets the place for its content, as tall as it likes, and
    /// returns how tall it was.
    pub fn scrolled(&mut self, view: Rect, scroll: &mut Scroll, draw: impl FnOnce(&mut Self, Rect) -> f32) {
        /// Knobs and outlines stick out a little.
        const AROUND: f32 = 8.0;
        let most = (scroll.height - view.h).max(0.0);
        let outer = rect(view.x - AROUND, view.y, view.w + 2.0 * AROUND + 6.0, view.h);
        if let Some(Event::Wheel(turns)) = self.event()
            && outer.has(self.mouse())
        {
            scroll.to -= turns * 72.0;
        }
        scroll.to = scroll.to.clamp(0.0, most);
        if (scroll.to - scroll.now).abs() < 0.2 || self.state.is_calm {
            scroll.now = scroll.to;
        } else {
            scroll.now += (scroll.to - scroll.now) * (1.0 - (-self.seconds() * 18.0).exp());
            self.keep_moving();
        }
        let down = scroll.now;
        let mut height = 0.0;
        self.inside(outer, |ui| height = draw(ui, rect(view.x, view.y - down, view.w, view.h)));
        if (height - scroll.height).abs() > 0.5 {
            scroll.height = height;
            self.again();
        }
        if most > 0.0 {
            let part = view.h / (view.h + most);
            let bar = rect(outer.right() - 4.0, view.y + down.min(most) / most * view.h * (1.0 - part), 3.0, view.h * part);
            self.paint.fill(bar, 1.5, white(0.24));
        }
    }

    /// A name that's `words` wide, a slider, and the value after it. The value is only shown if you can change it.
    pub fn named_slider(&mut self, name: &str, area: Rect, words: f32, value: &mut f64, range: (f64, f64), step: f64, write: impl Fn(f64) -> String) -> bool {
        const VALUE: f32 = 48.0;
        if words > 0.0 {
            self.label(name, rect(area.x, area.y, words, area.h), TEXT);
        }
        let is_changed = self.slider(name, rect(area.x + words, area.y, area.w - words - VALUE, area.h), value, range, step);
        if self.is_enabled() {
            self.paint.text(&write(*value), rect(area.right() - VALUE, area.y, VALUE, area.h), NORMAL, Align::Right, TEXT);
        }
        is_changed
    }
}

/// What you're typing.
#[derive(Default)]
pub struct Editor {
    owner: Id,
    text: Vec<char>,
    at: usize,
    /// The other end of the part that's selected
    from: usize,
    blink: f32,
}

impl Editor {
    fn selected(&self) -> std::ops::Range<usize> {
        self.at.min(self.from)..self.at.max(self.from)
    }

    fn insert(&mut self, new: &str, most: usize, has_lines: bool) {
        let range = self.selected();
        self.at = range.start;
        self.text.drain(range);
        for c in new.chars().filter(|&c| !c.is_control() || has_lines && c == '\n') {
            if self.text.len() < most {
                self.text.insert(self.at, c);
                self.at += 1;
            }
        }
        self.from = self.at;
    }
}

impl Ui<'_> {
    /// What the keyboard does in every box. Returns the key if it's for moving around, and whether Shift is down.
    fn type_into(&self, editor: &mut Editor, most: usize, has_lines: bool) -> Option<(Key, bool)> {
        match self.state.event {
            Some(Event::Letter(c)) if !c.is_control() => editor.insert(&c.to_string(), most, has_lines),
            Some(Event::Key(key, shift)) => match key {
                Key::Backspace | Key::Delete => {
                    if editor.selected().is_empty() {
                        editor.from = if key == Key::Delete { (editor.at + 1).min(editor.text.len()) } else { editor.at.saturating_sub(1) };
                    }
                    editor.insert("", most, has_lines);
                }
                Key::Command('A') => (editor.from, editor.at) = (0, editor.text.len()),
                Key::Command(c @ ('C' | 'X')) if !editor.selected().is_empty() => {
                    crate::system::copy(&editor.text[editor.selected()].iter().collect::<String>().replace('\n', "\r\n"));
                    if c == 'X' {
                        editor.insert("", most, has_lines);
                    }
                }
                Key::Command('V') => {
                    let words = crate::system::paste();
                    editor.insert(if has_lines { &words } else { words.trim() }, most, has_lines);
                }
                Key::Enter if has_lines => editor.insert("\n", most, true),
                // Done typing. If it wasn't something real, the box shows the old text again.
                Key::Enter => editor.owner = 0,
                key => return Some((key, shift)),
            },
            _ => {}
        }
        None
    }

    /// Room for as many lines as you like. It scrolls along with what you type, and `scroll` remembers how far.
    pub fn note_box(&mut self, name: &str, area: Rect, text: &str, most: usize, scroll: &mut f32, font: Font, color: Color) -> Option<String> {
        use windows::Win32::Graphics::DirectWrite::*;
        let me = id(name);
        let touch = self.touch(me, area, Pointer::Letters);
        self.describe(me, Role::Box, name, area, text.to_string(), false);
        let has_keyboard = self.state.focus == me;
        let mut editor = std::mem::take(&mut self.state.editor);
        if has_keyboard && editor.owner != me {
            let letters: Vec<char> = text.chars().collect();
            editor = Editor { owner: me, at: letters.len(), from: letters.len(), text: letters, blink: 0.0 };
        } else if !has_keyboard && editor.owner == me {
            editor.owner = 0;
        }
        let is_mine = has_keyboard && editor.owner == me;
        let before: String = if is_mine { editor.text.iter().collect() } else { text.to_string() };
        let moves = if is_mine { self.type_into(&mut editor, most, true) } else { None };
        let shown: String = if is_mine { editor.text.iter().collect() } else { before.clone() };
        let changed = (shown != before).then(|| shown.clone());

        // An empty line at the end also needs its place.
        let Ok(layout) = self.paint.layout(&format!("{shown}\u{200B}"), font, area.w) else {
            self.state.editor = editor;
            return changed;
        };
        let mut size = DWRITE_TEXT_METRICS::default();
        unsafe {
            let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK);
            let _ = layout.GetMetrics(&mut size);
        }
        // Windows counts some letters as two.
        let count = |to: usize| editor.text[..to.min(editor.text.len())].iter().map(|c| c.len_utf16()).sum::<usize>() as u32;
        let place = |to: usize| unsafe {
            let (mut x, mut y, mut spot) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
            let _ = layout.HitTestTextPosition(count(to), false, &mut x, &mut y, &mut spot);
            (x, y, spot.height)
        };
        let nearest = |x: f32, y: f32| unsafe {
            let (mut is_after, mut is_inside, mut spot) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
            let _ = layout.HitTestPoint(x, y, &mut is_after, &mut is_inside, &mut spot);
            let units = spot.textPosition + if is_after.as_bool() { spot.length } else { 0 };
            let (mut at, mut used) = (0, 0);
            while at < editor.text.len() && used < units {
                used += editor.text[at].len_utf16() as u32;
                at += 1;
            }
            at
        };

        if is_mine {
            let (x, y, line) = place(editor.at);
            let last = editor.text.len();
            let to = moves.and_then(|(key, shift)| {
                let at = match key {
                    Key::Left => editor.at.saturating_sub(1),
                    Key::Right => (editor.at + 1).min(last),
                    Key::Up if y < 1.0 => 0,
                    Key::Up => nearest(x, y - line / 2.0),
                    Key::Down if y + line * 1.5 > size.height => last,
                    Key::Down => nearest(x, y + line * 1.5),
                    Key::Home => nearest(0.0, y + line / 2.0),
                    Key::End => nearest(area.w, y + line / 2.0),
                    _ => return None,
                };
                Some((at, shift))
            });
            let to = match self.state.event {
                Some(Event::Press(x, y)) if touch.is_down => Some((nearest(x - area.x, y - area.y + *scroll), false)),
                Some(Event::Move(x, y)) if touch.is_down => Some((nearest(x - area.x, y - area.y + *scroll), true)),
                _ => to,
            };
            if let Some((at, keeps)) = to {
                editor.at = at;
                if !keeps {
                    editor.from = at;
                }
            }
            if matches!(self.state.event, Some(Event::Key(..) | Event::Letter(_) | Event::Press(..))) {
                editor.blink = 0.0;
                // Always shows the line you're in
                let (_, y, line) = place(editor.at);
                *scroll = scroll.min(y).max(y + line - area.h);
            }
        }
        if let Some(Event::Wheel(turns)) = self.event()
            && area.has(self.mouse())
        {
            *scroll -= turns * 40.0;
        }
        *scroll = scroll.clamp(0.0, (size.height - area.h).max(0.0));

        let selected = if is_mine { editor.selected() } else { 0..0 };
        let (caret, blink) = (place(editor.at), editor.blink);
        let marks = unsafe {
            let (from, to) = (count(selected.start), count(selected.end));
            let mut list = vec![DWRITE_HIT_TEST_METRICS::default(); 64];
            let mut found = 0;
            let is_ok = to > from && layout.HitTestTextRange(from, to - from, 0.0, 0.0, Some(&mut list), &mut found).is_ok();
            list.truncate(if is_ok { found as usize } else { 0 });
            list
        };
        let down = *scroll;
        self.inside(area, |ui| {
            for mark in marks {
                ui.paint.fill(rect(area.x + mark.left, area.y - down + mark.top, mark.width.max(3.0), mark.height), 2.0, rgb(0x2F7BFF).with(0.7));
            }
            ui.paint.draw_layout(&layout, area.x, area.y - down, color);
            if is_mine && blink % 1.06 < 0.53 {
                ui.paint.fill(rect((area.x + caret.0).round(), area.y - down + caret.1, 1.0, caret.2), 0.0, TEXT);
            }
        });
        if is_mine {
            editor.blink += self.seconds();
            self.keep_moving();
        }
        self.state.editor = editor;
        changed
    }

    /// A box to type in. Shows `text` until you click it. Returns what you typed, each time it changes.
    pub fn text_box(&mut self, name: &str, area: Rect, text: &str, most: usize) -> Option<String> {
        self.any_box(name, area, text, most, Font::new(14.0), 10.0)
    }

    /// The same for searching, with a button that clears it.
    pub fn search_box(&mut self, name: &str, area: Rect, text: &str, most: usize) -> Option<String> {
        let mut changed = self.any_box(name, area, text, most, NORMAL, 34.0);
        let is_empty = changed.as_deref().unwrap_or(text).is_empty();
        self.paint.text("\u{E721}", rect(area.x + 11.0, area.y, 16.0, area.h), Font::icons(13.0), Align::Center, SOFT);
        if is_empty {
            self.paint.text(name, area.inset_by(34.0, 0.0), NORMAL, Align::Left, SOFT);
            self.paint.text("Ctrl+F", area.inset_by(12.0, 0.0), SMALL, Align::Right, SOFT.with(0.7));
            return changed;
        }
        let clear = rect(area.right() - 30.0, area.y + 3.0, 27.0, area.h - 6.0);
        let me = id("Clear search");
        let touch = self.touch(me, clear, Pointer::Arrow);
        self.describe(me, Role::Button, "Clear search", clear, String::new(), false);
        if touch.is_over {
            self.paint.fill(clear, 5.0, CONTROL_OVER);
        }
        self.paint.text("\u{E711}", clear, Font::icons(10.0), Align::Center, TEXT);
        if touch.has_focus {
            self.paint.outline(clear, 5.0, 2.0, white(1.0));
        }
        if touch.is_clicked {
            self.state.editor.owner = 0;
            self.focus(id(name));
            changed = Some(String::new());
        }
        changed
    }

    /// The same without a box around it, until you type in it.
    pub fn line_box(&mut self, name: &str, area: Rect, text: &str, most: usize) -> Option<String> {
        self.any_box(name, area, text, most, NORMAL, 4.0)
    }

    fn any_box(&mut self, name: &str, area: Rect, text: &str, most: usize, font: Font, edge: f32) -> Option<String> {
        let is_plain = edge < 10.0;
        let me = id(name);
        let touch = self.touch(me, area, Pointer::Letters);
        self.describe(me, Role::Box, name, area, text.to_string(), false);
        let has_keyboard = self.state.focus == me;
        let inner = area.inset_by(edge, 0.0);
        let mut editor = std::mem::take(&mut self.state.editor);
        let mut changed = None;

        if has_keyboard && editor.owner != me {
            editor = Editor { owner: me, text: text.chars().collect(), ..Default::default() };
            editor.at = editor.text.len();
        } else if !has_keyboard && editor.owner == me {
            editor.owner = 0;
        }

        if has_keyboard {
            let words = |e: &Editor| e.text.iter().collect::<String>();
            let width = |e: &Editor, to: usize| self.paint.measure(&e.text[..to].iter().collect::<String>(), font).0;
            let before = words(&editor);
            let moves = self.type_into(&mut editor, most, false);
            let last = editor.text.len();
            let to = match moves {
                Some((Key::Left, shift)) => Some((editor.at.saturating_sub(1), shift)),
                Some((Key::Right, shift)) => Some(((editor.at + 1).min(last), shift)),
                Some((Key::Home, shift)) => Some((0, shift)),
                Some((Key::End, shift)) => Some((last, shift)),
                _ => None,
            };
            match self.state.event {
                Some(Event::Press(x, _)) | Some(Event::Move(x, _)) if touch.is_down => {
                    let near = (0..=last).min_by(|&a, &b| {
                        let far = |i| (inner.x + width(&editor, i) - x).abs();
                        far(a).total_cmp(&far(b))
                    });
                    editor.at = near.unwrap_or(last);
                    if matches!(self.state.event, Some(Event::Press(..))) {
                        editor.from = editor.at;
                    }
                }
                _ => {}
            }
            if let Some((at, shift)) = to {
                editor.at = at;
                if !shift {
                    editor.from = at;
                }
            }
            if self.state.event.is_some() {
                editor.blink = 0.0;
            }
            if words(&editor) != before {
                changed = Some(words(&editor));
            }
        }

        let shown = if has_keyboard && editor.owner == me { editor.text.iter().collect() } else { text.to_string() };
        if !is_plain || has_keyboard {
            self.paint.fill(area, 6.0, CONTROL);
        }
        if has_keyboard {
            self.paint.outline(area, 6.0, 1.0, white(if is_plain { 0.3 } else { 0.7 }));
            let place = |i: usize| inner.x + self.paint.measure(&editor.text[..i.min(editor.text.len())].iter().collect::<String>(), font).0;
            let selected = editor.selected();
            if editor.owner == me && !selected.is_empty() {
                let (a, b) = (place(selected.start), place(selected.end));
                self.paint.fill(rect(a, area.y + 8.0, b - a, area.h - 16.0), 2.0, rgb(0x2F7BFF).with(0.7));
            }
        }
        self.paint.text(&shown, inner, font, Align::Left, TEXT.with(self.strength()));
        if has_keyboard && editor.owner == me {
            editor.blink += self.seconds();
            if editor.blink % 1.06 < 0.53 {
                let x = inner.x + self.paint.measure(&editor.text[..editor.at.min(editor.text.len())].iter().collect::<String>(), font).0;
                self.paint.fill(rect(x.round(), area.y + 9.0, 1.0, area.h - 18.0), 0.0, TEXT);
            }
            self.keep_moving();
        }
        self.state.editor = editor;
        changed
    }
}
