//! The first page: finished themes for everything at once, and what's on.

use super::*;
use crate::{
    extras::{cursors::CursorSet, widgets},
    taskbar::look::{ClockStyle, Face, Shape, TimeColor},
    views::window_picture,
};

/// A look for windows, taskbar, pop-ups, cursors and widgets together. To add one, copy a line and change it.
pub(super) struct Theme {
    pub name: &'static str,
    pub words: &'static str,
    bar: Look,
    windows: (Glass, u32, f64),
    cursors: CursorSet,
    /// What glows in the widgets
    accent: (u32, u32),
}

#[rustfmt::skip]
pub(super) const THEMES: [Theme; 8] = [
    Theme { name: "Windows", words: "The way it came", bar: Look::NORMAL, windows: (Glass::Normal, 0x101826, 0.45), cursors: CursorSet::Windows, accent: (0x5CF0FF, 0x5B7CFF) },
    Theme { name: "Glow", words: "Deep blue glass", bar: bar(Style::Blur, 0x2146D8, 0.36, Shape::Floating), windows: (Glass::Blur, 0x0B1B4A, 0.5), cursors: CursorSet::Glow, accent: (0x5CF0FF, 0x4B5BFF) },
    Theme { name: "Crystal", words: "As clear as it gets", bar: bar(Style::Clear, 0xFFFFFF, 0.0, Shape::Full), windows: (Glass::Clear, 0x080C14, 0.45), cursors: CursorSet::Snow, accent: (0xFFFFFF, 0xB9CBE4) },
    Theme { name: "Frost", words: "Milky and bright", bar: bar(Style::Blur, 0xFFFFFF, 0.14, Shape::Floating), windows: (Glass::Blur, 0x4A5668, 0.42), cursors: CursorSet::Snow, accent: (0xFFFFFF, 0xA9D4FF) },
    Theme { name: "Night", words: "Dark and calm", bar: bar(Style::Blur, 0x000000, 0.55, Shape::Split), windows: (Glass::Blur, 0x000000, 0.62), cursors: CursorSet::Night, accent: (0xDCE4F2, 0x7F8CA6) },
    Theme { name: "Ocean", words: "Cool water", bar: bar(Style::Blur, 0x0060FF, 0.4, Shape::Split), windows: (Glass::Blur, 0x04345C, 0.52), cursors: CursorSet::Ocean, accent: (0x5FE3FF, 0x1D7DFF) },
    Theme { name: "Sunset", words: "Warm evening light", bar: bar(Style::Blur, 0xFF4A1F, 0.4, Shape::Floating), windows: (Glass::Blur, 0x4A1626, 0.55), cursors: CursorSet::Sunset, accent: (0xFFC24B, 0xFF4B6E) },
    Theme { name: "Mint", words: "Fresh green", bar: bar(Style::Clear, 0x1FD49A, 0.35, Shape::Split), windows: (Glass::Blur, 0x06382C, 0.52), cursors: CursorSet::Mint, accent: (0x9BFFD0, 0x10C98B) },
];

const fn bar(style: Style, color: u32, tint: f64, shape: Shape) -> Look {
    Look { style, color: rgb(color), tint, shape, gap: 6.0, corner: 14.0 }
}

impl Theme {
    fn windows(&self) -> WindowLook {
        WindowLook { glass: self.windows.0, color: rgb(self.windows.1), tint: self.windows.2, ..WindowLook::NORMAL }
    }

    fn put_on(&self, draft: &mut Draft) {
        draft.look = self.bar;
        // Which windows you wanted stays the way it was.
        draft.windows = self.windows().on(&draft.windows);
        draft.corner.popups = Popups { style: self.bar.style, ..Popups::NORMAL };
        draft.cursors.set = self.cursors;
        let look = &mut draft.widgets;
        (look.color, look.tint) = (rgb(self.windows.1), self.windows.2);
        (look.accent, look.accent2) = (rgb(self.accent.0), rgb(self.accent.1));
    }

    fn is_on(&self, draft: &Draft) -> bool {
        let windows = self.windows();
        let same_windows = if windows.glass == Glass::Normal { draft.windows.glass == Glass::Normal } else { draft.windows == windows.on(&draft.windows) };
        self.bar.looks_like(&draft.look) && same_windows && draft.corner.popups.style == self.bar.style && draft.cursors.set == self.cursors
    }
}

impl Scheme {
    fn windows(&self) -> WindowLook {
        WindowLook { glass: self.glass, color: self.color, tint: self.tint, ..WindowLook::NORMAL }
    }

    fn put_on(&self, draft: &mut Draft) {
        let (one, two) = self.accent;
        draft.look = self.bar;
        // Which windows you wanted stays the way it was.
        draft.windows = self.windows().on(&draft.windows);
        let popups = &mut draft.corner.popups;
        (popups.style, popups.has_own_color) = (self.bar.style, false);
        let face = &mut draft.corner.face;
        (face.colors, face.color, face.color2) = (TimeColor::Two, one, two);
        let quick = &mut draft.corner.quick;
        if quick.is_on() {
            (quick.colors, quick.color, quick.color2) = (TimeColor::Two, one, two);
        }
        let cursors = &mut draft.cursors;
        (cursors.set, cursors.color, cursors.color2, cursors.has_two) = (CursorSet::Own, one, two, true);
        let look = &mut draft.widgets;
        (look.color, look.tint, look.accent, look.accent2) = (self.color, self.tint, one, two);
        if look.clock.face.colors != TimeColor::Usual {
            (look.clock.face.color, look.clock.face.color2) = (one, two);
        }
    }

    fn is_on(&self, draft: &Draft) -> bool {
        let mut new = draft.clone();
        self.put_on(&mut new);
        new == *draft
    }
}

impl MainView {
    /// The colors of your wallpaper, and what they could look like. Returns how tall it is.
    fn draw_schemes(&mut self, ui: &mut Ui, area: Rect) -> f32 {
        const HIGH: f32 = 232.0;
        let plate = rect(area.x, area.y, area.w, HIGH);
        ui.paint.fill(plate, 10.0, PLATE);
        let picture = rect(plate.x + 14.0, plate.y + 14.0, (plate.w * 0.4).min(360.0), HIGH - 28.0);
        let on = self.schemes.iter().position(|s| s.is_on(&self.draft));
        let (windows, bar) = match on {
            Some(i) => (self.schemes[i].windows(), self.schemes[i].bar),
            None => (self.draft.windows, self.draft.look),
        };
        window_picture::theme(ui, &self.wallpaper, picture, &windows, &bar);

        let (x, w) = (picture.right() + 20.0, plate.right() - picture.right() - 36.0);
        let mut y = plate.y + 14.0;
        let name = "Made from your wallpaper";
        ui.paint.text(name, rect(x, y, w, 22.0), HEADING, Align::Left, TEXT);
        // The colors in it, as many as fit next to that
        let room = (w - ui.paint.measure(name, HEADING).0 - 8.0).max(0.0) / 20.0;
        for (i, color) in scheme::swatches(&self.colors).into_iter().take(room as usize).enumerate() {
            let (cx, cy) = (plate.right() - 26.0 - i as f32 * 20.0, y + 11.0);
            ui.paint.dot(cx, cy, 15.0, color);
            ui.paint.ring(cx, cy, 15.0, 1.0, white(0.3));
        }
        y += 23.0;
        ui.paint.text("Windows, taskbar, pop-ups, clock, cursors and widgets all match it.", rect(x, y, w, 18.0), SMALL, Align::Left, SOFT);
        y += 28.0;
        let wide = (w - 30.0) / 4.0;
        let mut picked = None;
        for (i, scheme) in self.schemes.iter().enumerate() {
            let place = rect(x + i as f32 * (wide + 10.0), y, wide, 92.0);
            if ui.picture_choice(scheme.name, place, on == Some(i), |ui, at| {
                window_picture::theme(ui, &self.wallpaper, at, &scheme.windows(), &scheme.bar);
                ui.paint.inside(at, 6.0, 1.0, || ui.paint.fill(rect(at.x, at.bottom() - 26.0, at.w, 26.0), 0.0, Ink::down(rect(0.0, at.bottom() - 26.0, 1.0, 26.0), &[(0.0, black(0.0)), (0.5, black(0.6)), (1.0, black(0.75))])));
                let bar = rect(at.right() - 20.0, at.bottom() - 13.0, 13.0, 5.0);
                ui.paint.fill(bar, 2.5, Ink::across(bar, &[(0.0, scheme.accent.0), (1.0, scheme.accent.1)]));
            }) {
                picked = Some(*scheme);
            }
        }
        if let Some(scheme) = picked {
            scheme.put_on(&mut self.draft);
        }
        y += 92.0 + 14.0;
        let words = "Choose another picture…";
        let pick = rect(x, y, ui.button_width(words), 32.0);
        if ui.button(words, pick) {
            ui.wish(Wish::Pick(Pictures::Wallpaper));
        }
        if self.draft.wallpaper.is_some() {
            let keep = rect(pick.right() + 8.0, y, ui.button_width("Keep my wallpaper"), 32.0);
            if ui.button("Keep my wallpaper", keep) {
                self.draft.wallpaper = None;
                self.look_at_wallpaper();
                ui.again();
            }
        }
        HIGH
    }

    pub(super) fn draw_home(&mut self, ui: &mut Ui, area: Rect) -> f32 {
        const HIGH: f32 = 158.0;
        let (x, w, mut y) = (area.x, area.w, area.y);
        y += self.draw_schemes(ui, area) + 20.0;
        ui.heading("Themes", "A finished look in one click", x, y, w);
        y += 32.0;
        let wide = (w - 36.0) / 4.0;
        for (i, theme) in THEMES.iter().enumerate() {
            let place = rect(x + (i % 4) as f32 * (wide + 12.0), y + (i / 4) as f32 * (HIGH + 12.0), wide, HIGH);
            let is_on = theme.is_on(&self.draft);
            if ui.card(theme.name, theme.words, place, is_on, |ui, at| window_picture::theme(ui, &self.wallpaper, at, &theme.windows(), &theme.bar)) {
                theme.put_on(&mut self.draft);
            }
        }
        y += 2.0 * HIGH + 12.0 + 22.0;

        ui.heading("What's on", "Click one to change it", x, y, w);
        y += 32.0;
        let wide = (w - GAP) / 2.0;
        let parts = [Page::Windows, Page::Explorer, Page::Taskbar, Page::Clock, Page::Popups, Page::Music, Page::Cursors, Page::Widgets];
        for (i, page) in parts.into_iter().enumerate() {
            let Some((_, name, icon, _)) = Page::ALL.into_iter().find(|(p, ..)| *p == page) else { continue };
            let place = rect(x + (i % 2) as f32 * (wide + GAP), y + (i / 2) as f32 * (ROW + GAP), wide, ROW);
            let words = self.about(page);
            let is_new = !self.draft.is_same(&self.applied, page);
            let dot = if is_new { WAITING } else if words.is_some() { GOOD } else { white(0.18) };
            if ui.link_row(place, icon, name, words.as_deref().unwrap_or("Normal"), Some(dot)) {
                self.go_to(page);
                ui.again();
            }
        }
        y + 4.0 * (ROW + GAP) - area.y
    }

    /// What's on in one part, in a few words. Nothing if it's all normal.
    fn about(&self, page: Page) -> Option<String> {
        let draft = &self.draft;
        let list = |parts: &[(bool, &str)]| {
            let on: Vec<&str> = parts.iter().filter(|(is_on, _)| *is_on).map(|(_, name)| *name).collect();
            (!on.is_empty()).then(|| {
                let mut words = on.join(", ").to_lowercase();
                if let Some(first) = words.get_mut(..1) {
                    first.make_ascii_uppercase();
                }
                words
            })
        };
        let look = &draft.look;
        match page {
            Page::Windows => {
                let name = Glass::ALL.iter().find(|(glass, ..)| *glass == draft.windows.glass).map_or("", |(_, name, _)| name);
                list(&[(draft.windows.is_on(), name), (draft.apps.is_on && !draft.apps.names.is_empty(), "other apps")])
            }
            Page::Explorer => {
                let (more, options) = (&draft.explorer, &draft.options);
                list(&[
                    (more.folder_sizes, "folder sizes"),
                    (more.smooth_scrolling, "smooth scrolling"),
                    (more.round_bars, "round disk bars"),
                    (options.shows_endings, "file endings"),
                    (options.shows_hidden, "hidden files"),
                    (options.is_compact, "compact rows"),
                    (options.has_old_menu, "old menu"),
                ])
            }
            Page::Taskbar => list(&[
                (look.style != Style::Normal, Style::ALL[look.style as usize].1),
                (look.floats() && look.shape == Shape::Floating, "floating"),
                (look.floats() && look.shape == Shape::Split, "split"),
            ]),
            Page::Clock => {
                let corner = &draft.corner;
                let name = ClockStyle::ALL.iter().find(|(clock, _)| *clock == corner.clock).map_or("", |(_, name)| name);
                list(&[
                    (corner.clock != ClockStyle::Windows, name),
                    (!corner.face.looks_like(&Face::NORMAL), "your letters"),
                    (corner.shows_seconds, "seconds"),
                    (corner.hides_arrow, "no arrow"),
                    (corner.hides_language, "no language"),
                ])
            }
            Page::Popups => {
                let popups = &draft.corner.popups;
                list(&[(popups.is_on(), Style::ALL[popups.style as usize].1), (popups.is_on() && popups.edge.glows(), "glowing edge"), (draft.corner.quick.is_on(), "quick settings")])
            }
            Page::Music => list(&[(draft.music.is_on, "On your taskbar")]),
            Page::Cursors => {
                let name = CursorSet::ALL.iter().find(|(set, _)| *set == draft.cursors.set).map_or("", |(_, name)| name);
                list(&[(draft.cursors.set != CursorSet::Windows, name)])
            }
            Page::Widgets => list(&widgets::Kind::ALL.map(|(kind, name, _)| (draft.widgets.has(kind), name))),
            Page::Home | Page::Options => None,
        }
    }
}
