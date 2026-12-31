//! Finds everything you can change, by its name or by another word for it. Then it takes you there and lights it up.

use super::{home::THEMES, *};
use crate::{
    extras::{cursors::CursorSet, widgets},
    taskbar::look::{ClockStyle, QUICK_THEMES, READY},
};
use std::sync::LazyLock;

/// One thing you can find
#[derive(Clone, Copy, Debug)]
pub(super) struct Entry {
    page: Page,
    /// Where on the page it is, if that helps
    part: &'static str,
    name: &'static str,
    /// What it's called on its page. If it's not always there, the next one after a | is close to it.
    control: &'static str,
    /// Other words for it
    words: &'static str,
}

const QUICK: &str = "Quick settings";

#[rustfmt::skip]
const LIST: &[(Page, &str, &str, &str, &str)] = &[
    (Page::Home, "", "Colors from your wallpaper", "Choose another picture…", "match background picture scheme automatic"),
    (Page::Home, "", "Change your wallpaper", "Choose another picture…", "background picture photo desktop"),
    (Page::Home, "", "Themes", "Themes", "preset look style skin"),

    (Page::Windows, "Use it on", "File Explorer", "File Explorer", "folders glass transparent see-through"),
    (Page::Windows, "Use it on", "Tabs and address bar", "Tabs and address bar", "top title explorer"),
    (Page::Windows, "Use it on", "Control Panel", "Control Panel", "old settings"),
    (Page::Windows, "Use it on", "Small windows", "Small windows", "properties dialogs copying"),
    (Page::Windows, "Use it on", "Settings app", "Settings app", "windows settings"),
    (Page::Windows, "Use it on", "Task Manager", "Task Manager", "processes performance administrator permission"),
    (Page::Windows, "", "Color of windows", "Color", "hex picker tint folders"),
    (Page::Windows, "", "Strength of the color", "Strength", "tint opacity transparency see-through"),
    (Page::Windows, "Other apps", "See-through apps", "See-through apps", "transparent opacity programs other"),

    (Page::Explorer, "", "Folder sizes", "Folder sizes", "big megabytes gigabytes sort"),
    (Page::Explorer, "", "Smooth scrolling", "Smooth scrolling", "mouse wheel glide"),
    (Page::Explorer, "Smooth scrolling", "Distance", "Distance", "scroll speed far wheel"),
    (Page::Explorer, "Smooth scrolling", "Glide", "Glide", "scroll time slow long wheel"),
    (Page::Explorer, "", "Round disk bars", "Round disk bars", "drive storage space full corners"),
    (Page::Explorer, "", "File endings", "File endings", "extensions types txt png exe"),
    (Page::Explorer, "", "Hidden files", "Hidden files", "show invisible"),
    (Page::Explorer, "", "Compact rows", "Compact rows", "dense small spacing"),
    (Page::Explorer, "", "Check boxes", "Check boxes", "select pick files"),
    (Page::Explorer, "", "Open in This PC", "Open in This PC", "start home computer"),
    (Page::Explorer, "", "Old right-click menu", "Old right-click menu", "context classic windows 10 show more options"),

    (Page::Taskbar, "", "Position", "Position", "move left right top bottom side"),
    (Page::Taskbar, "", "Icons in the center", "Icons", "centre left align middle start button"),
    (Page::Taskbar, "", "Finished looks", "Looks", "preset ready theme"),
    (Page::Taskbar, "", "Glass for the taskbar", "Style", "style transparent see-through blur clear solid"),
    (Page::Taskbar, "", "Shape of the taskbar", "Shape", "floating split round full width islands dock"),
    (Page::Taskbar, "", "Corners", "Corners", "round radius"),
    (Page::Taskbar, "", "Gap", "Gap", "space margin around distance"),
    (Page::Taskbar, "", "Tint", "Tint", "strength opacity transparency"),
    (Page::Taskbar, "", "Color of the taskbar", "Color", "hex picker"),

    (Page::Clock, "", "Show the date", "Show the date", "day hide"),
    (Page::Clock, "", "Show seconds", "Show seconds", "time"),
    (Page::Clock, "", "Letters of the clock", "Letters", "font typeface numbers"),
    (Page::Clock, "", "How bold the clock is", "How bold", "weight thick thin light"),
    (Page::Clock, "", "Size of the clock", "Size", "bigger smaller large"),
    (Page::Clock, "", "Color of the time", "Color of the time", "gradient rainbow clock"),
    (Page::Clock, "", "Color the date too", "Color the date too|Color of the time", "clock"),
    (Page::Clock, "", "12 or 24 hours", "Hours", "am pm format time"),
    (Page::Clock, "", "How the date is written", "Date", "format day month year"),
    (Page::Clock, "", "Hide the arrow", "Hide the arrow", "hidden icons tray chevron"),
    (Page::Clock, "", "Hide the language", "Hide the language", "keyboard layout input eng"),

    (Page::Popups, "Use it on", "Start menu", "Start menu", "glass transparent see-through"),
    (Page::Popups, "Use it on", "Quick settings", "Quick settings", "glass wifi volume panel"),
    (Page::Popups, "Use it on", "Notifications", "Notifications", "calendar action center glass"),
    (Page::Popups, "Use it on", "Hidden icons", "Hidden icons", "tray arrow glass"),
    (Page::Popups, "", "Edge of pop-ups", "Edge", "border outline line"),
    (Page::Popups, "", "Glow around pop-ups", "Glow", "light edge shine"),
    (Page::Popups, "", "Roundness", "Roundness", "corners radius round"),
    (Page::Popups, "", "Color of pop-ups", "Color", "hex picker own"),
    (Page::Popups, "", "Strength of the color", "Strength", "tint opacity"),
    (Page::Popups, "", "See-through pop-ups", "See-through", "transparent opacity"),
    (Page::Popups, QUICK, "Shape of the buttons", "Shape of buttons", "round square pill tiles"),
    (Page::Popups, QUICK, "Buttons that are off", "Buttons that are off", "tiles inactive"),
    (Page::Popups, QUICK, "Volume bar", "Volume bar", "slider brightness sound"),
    (Page::Popups, QUICK, "Color of the buttons", "Color of buttons", "tiles wifi bluetooth"),

    (Page::Music, "", "Show your song on the taskbar", "Show your song on the taskbar", "spotify player media now playing track music"),
    (Page::Music, "Animation", "While a song plays", "While a song plays", "bars wave record pulse visualizer move"),
    (Page::Music, "Animation", "Sliding words", "Sliding words", "long title scroll"),
    (Page::Music, "Animation", "Progress line", "Progress line", "time bar song"),
    (Page::Music, "Animation", "Color of the music", "Color of the music", "cover own"),
    (Page::Music, "Lyrics", "Show the lyrics", "Show the lyrics", "words sing karaoke text song"),
    (Page::Music, "Lyrics", "Glowing lyrics", "Glowing lyrics", "words light shine"),
    (Page::Music, "Look", "Place of the song", "Place", "left clock position"),
    (Page::Music, "Look", "Room for the words", "Room for the words", "width wide long"),
    (Page::Music, "Look", "Cover", "Cover", "album art picture"),
    (Page::Music, "Look", "Artist", "Artist", "singer band name"),
    (Page::Music, "Look", "Buttons", "Buttons", "skip pause play next back previous"),
    (Page::Music, "Look", "Only Spotify", "Only Spotify", "browser videos ignore"),
    (Page::Music, "Look", "Only on the main screen", "Only on the main screen", "monitor display second"),

    (Page::Cursors, "", "Shape of the cursor", "Shape", "mouse pointer arrow"),
    (Page::Cursors, "", "Size of the cursor", "Size", "mouse pointer bigger smaller"),
    (Page::Cursors, "", "Tilt", "Tilt", "mouse angle turn rotate"),
    (Page::Cursors, "", "Glow around the cursor", "Glow", "mouse light shine"),
    (Page::Cursors, "", "Shadow", "Shadow", "mouse dark soft"),
    (Page::Cursors, "", "Edge of the cursor", "Edge of cursors", "mouse border outline"),
    (Page::Cursors, "", "Color of the cursor", "Color of cursors|Color|Shape", "mouse gradient hex"),
    (Page::Cursors, "", "Draw your own cursor", "Draw it yourself|Shape", "mouse designer paint custom make pixel"),
    (Page::Cursors, "", "Cursor from a picture", "Open a picture…|Draw it yourself|Shape", "mouse image import png"),

    (Page::Widgets, "Look", "Blur behind widgets", "Blur", "glass"),
    (Page::Widgets, "Look", "Lock them in place", "Lock them in place", "move drag stuck"),
    (Page::Widgets, "Look", "Size of widgets", "Size of widgets", "bigger smaller"),
    (Page::Widgets, "", "Color of widgets", "Color of", "light glass hex"),
    (Page::Widgets, "Screens", "On all of your screens", "On all of your screens", "monitor display second dual"),
    (Page::Widgets, "Screens", "Put them back in a row", "Put them back in a row", "tidy reset position lost"),
    (Page::Widgets, "", "Your town", "Your town|Weather", "city location weather place"),
    (Page::Widgets, "", "Degrees", "Degrees|Weather", "celsius fahrenheit temperature weather"),

    (Page::Options, "", "Start with Windows", "Start with Windows", "autostart boot sign in startup"),
    (Page::Options, "", "Start hidden", "Start hidden", "tray quiet minimized"),
    (Page::Options, "", "Keep running when closed", "Keep running when closed", "tray background exit"),
    (Page::Options, "This window", "Background", "Background", "glass solid glowui"),
    (Page::Options, "This window", "Transparency", "Transparency", "glass see-through glowui"),
    (Page::Options, "This window", "Soft light", "Soft light", "glow corners"),
    (Page::Options, "", "Save a backup", "Save a backup", "export share file copy"),
    (Page::Options, "", "Open a backup", "Open a backup", "import restore load file"),
    (Page::Options, "", "Take back the permission for Task Manager", TAKE_BACK, "administrator remove"),
    (Page::Options, "", "About", "About", "version glowware open source internet"),
    (Page::Options, "", "Everything back to normal", "Everything back to normal", "reset undo default remove off windows"),
    (Page::Options, "", "Exit GlowUI", "Exit GlowUI", "quit close stop"),
];

/// The list, and everything that has a name of its own, such as the themes
static ALL: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    let entry = |page, part, name, words| Entry { page, part, name, control: name, words };
    // The pages themselves have nothing to light up.
    let mut all: Vec<Entry> = Page::ALL.map(|(page, name, _, words)| Entry { control: "", ..entry(page, "", name, words) }).into();
    all.extend(LIST.iter().map(|&(page, part, name, control, words)| Entry { page, part, name, control, words }));
    all.extend(THEMES.iter().map(|theme| entry(Page::Home, "Themes", theme.name, theme.words)));
    all.extend(Glass::ALL.map(|(_, name, words)| Entry { words: if words.contains("see-through") { "glass transparent see-through" } else { words }, ..entry(Page::Windows, "Glass", name, words) }));
    all.extend(READY.iter().map(|(name, _)| entry(Page::Taskbar, "Looks", name, "preset")));
    all.extend(ClockStyle::ALL.map(|(_, name)| entry(Page::Clock, "Kinds of clocks", name, "style")));
    all.extend(QUICK_THEMES.iter().map(|(name, _)| entry(Page::Popups, QUICK, name, "theme look")));
    all.extend(CursorSet::ALL.map(|(_, name)| entry(Page::Cursors, "Sets", name, "mouse pointer")));
    all.extend(widgets::Kind::ALL.map(|(_, name, words)| entry(Page::Widgets, "", name, words)));
    all
});

/// Small letters, and one way to write words that have two.
fn plain(words: &str) -> String {
    let words = words.to_lowercase().replace("colour", "color").replace("centre", "center").replace("grey", "gray");
    words.chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect()
}

/// True if you probably meant that word: one letter more, less or different, or two that switched places.
fn is_close(typed: &str, word: &str) -> bool {
    let (typed, word): (Vec<char>, Vec<char>) = (typed.chars().collect(), word.chars().collect());
    if typed.len() < 4 || typed.first() != word.first() {
        return false;
    }
    let same = typed.iter().zip(&word).take_while(|(a, b)| a == b).count();
    let (rest, other) = (&typed[same..], &word[same..]);
    let begins = |long: &[char], short: &[char]| long.starts_with(short);
    if rest.is_empty() {
        return true;
    }
    begins(other, &rest[1..]) // one too many
        || other.len() > 1 && begins(&other[1..], rest) // one is missing
        || !other.is_empty() && begins(&other[1..], &rest[1..]) // a wrong one
        || rest.len() > 1 && other.len() > 1 && rest[0] == other[1] && rest[1] == other[0] && begins(&other[2..], &rest[2..])
}

impl Entry {
    /// How well it fits, 0 is best. Every word you typed has to be in there somewhere.
    fn fits(&self, typed: &str) -> Option<u32> {
        let name = plain(self.name);
        if name.trim() == typed {
            return Some(0);
        }
        if name.starts_with(typed) {
            return Some(1);
        }
        let more = plain(&format!("{} {} {}", self.words, self.part, self.page.name()));
        let mut worst = 0;
        for word in typed.split_whitespace() {
            let (mut names, mut others) = (name.split_whitespace(), more.split_whitespace());
            let score = if names.clone().any(|w| w.starts_with(word)) {
                2
            } else if others.clone().any(|w| w.starts_with(word)) {
                4
            } else if names.any(|w| is_close(word, w)) {
                6
            } else if others.any(|w| is_close(word, w)) {
                7
            } else {
                return None;
            };
            worst = worst.max(score);
        }
        Some(worst)
    }

    fn about(&self) -> String {
        let page = self.page.name();
        if self.control.is_empty() {
            return "The whole page".into();
        }
        if self.part.is_empty() { page.into() } else { format!("{page}  ›  {}", self.part) }
    }
}

const MOST: usize = 9;
const TAKE_BACK: &str = "Take back the permission for Task Manager";

/// The best ones first
fn find(typed: &str) -> Vec<Entry> {
    let typed = plain(typed);
    let typed = typed.split_whitespace().collect::<Vec<_>>().join(" ");
    if typed.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(u32, &Entry)> = ALL.iter().filter_map(|entry| Some((entry.fits(&typed)?, entry))).collect();
    found.sort_by_key(|(score, _)| *score); // the ones that fit as well stay in the order of the pages
    found.into_iter().take(MOST).map(|(_, entry)| *entry).collect()
}

#[derive(Default)]
pub(super) struct Search {
    typed: String,
    found: Vec<Entry>,
    /// The one that opens when you press Enter
    at: usize,
    scroll: Scroll,
    /// What it's showing you now, and for how many seconds already
    spot: Option<(&'static str, f32)>,
}

const NAME: &str = "Search";
const ROOM: f32 = ROW + GAP;

impl Search {
    pub fn is_on(&self) -> bool {
        !self.typed.is_empty()
    }

    pub fn clear(&mut self) {
        (self.typed, self.found, self.at) = (String::new(), Vec::new(), 0);
    }

    /// For screen readers
    pub fn status(&self) -> String {
        match self.found.get(self.at) {
            Some(entry) => format!("{} of {}: {}, {}", self.at + 1, self.found.len(), entry.name, entry.about()),
            None => "Nothing found".into(),
        }
    }
}

impl MainView {
    /// The box at the top of the window. Ctrl+F goes there, and so does typing while nothing else listens.
    pub(super) fn draw_search(&mut self, ui: &mut Ui, area: Rect) {
        let me = id(NAME);
        let is_typing = ui.state.focus() == me;
        match ui.event() {
            Some(Event::Key(Key::Command('F'), _)) => ui.focus(me),
            Some(Event::Letter(c)) if ui.state.focus() == 0 && c.is_alphanumeric() => ui.focus(me),
            Some(Event::Key(key, _)) if is_typing && self.search.is_on() => {
                let count = self.search.found.len();
                match key {
                    Key::Down if count > 0 => self.search.at = (self.search.at + 1) % count,
                    Key::Up if count > 0 => self.search.at = (self.search.at + count - 1) % count,
                    Key::Enter => {
                        if let Some(entry) = self.search.found.get(self.search.at).copied() {
                            self.show(ui, entry);
                        }
                    }
                    Key::Escape => {
                        self.search.clear();
                        ui.state.editor = Default::default();
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        if let Some(typed) = ui.search_box(NAME, area, &self.search.typed, 40) {
            self.search.found = find(&typed);
            // That row is only there once you've said yes.
            self.search.found.retain(|entry| self.tasks.is_given || entry.control != TAKE_BACK);
            (self.search.typed, self.search.at, self.search.scroll) = (typed, 0, Scroll::default());
        }
    }

    pub(super) fn draw_found(&mut self, ui: &mut Ui, area: Rect) {
        ui.paint.text(NAME, rect(area.x, 42.0, 400.0, 36.0), PAGE_FONT, Align::Left, TEXT);
        let words = match self.search.found.len() {
            0 => "Nothing found. Try another word, such as blur, clock or song.",
            _ => "Click one, or press Enter for the one that's lit.",
        };
        ui.paint.text(words, rect(area.x, 79.0, area.w, 20.0), NORMAL, Align::Left, SOFT);
        let below = rect(area.x, 114.0, area.w, area.bottom() - 114.0);
        let mut scroll = self.search.scroll;
        let mut opened = None;
        ui.scrolled(below, &mut scroll, |ui, area| {
            for (i, entry) in self.search.found.iter().enumerate() {
                let place = rect(area.x, area.y + i as f32 * ROOM, area.w, ROW);
                if ui.found_row(i, place, entry.page.icon(), entry.name, &entry.about(), i == self.search.at) {
                    opened = Some(*entry);
                }
            }
            self.search.found.len() as f32 * ROOM + 20.0
        });
        if matches!(ui.event(), Some(Event::Key(Key::Up | Key::Down, _))) {
            scroll.show(below, rect(below.x, self.search.at as f32 * ROOM, below.w, ROW));
        }
        self.search.scroll = scroll;
        if let Some(entry) = opened {
            self.show(ui, entry);
        }
    }

    /// Goes to the page something is on.
    fn show(&mut self, ui: &mut Ui, entry: Entry) {
        self.search.clear();
        self.go_to(entry.page);
        if entry.page == Page::Popups {
            self.is_for_quick = entry.part == QUICK;
        }
        self.search.spot = Some((entry.control, 0.0));
        ui.focus(0);
        ui.again();
    }

    /// Draws a page, and lights up what you were looking for. `view` is the part of it that scrolls.
    pub(super) fn with_spot(&mut self, ui: &mut Ui, view: Rect, draw: impl FnOnce(&mut Self, &mut Ui)) {
        const FADE: f32 = 0.35;
        const LONG: f32 = 2.6;
        let Some((control, seconds)) = self.search.spot else { return draw(self, ui) };
        ui.state.wanted = Some(Wanted::new(control));
        let page = self.page;
        draw(self, ui);
        let found = ui.state.wanted.take().and_then(|wanted| wanted.found);
        let now = seconds + ui.seconds();
        self.search.spot = (page == self.page && now < LONG).then_some((control, now));
        ui.keep_moving();
        #[cfg(feature = "film")]
        if seconds == 0.0 {
            println!(" -> {}", found.as_ref().map_or("NOTHING".into(), |f| format!("{:.0},{:.0} {:.0}x{:.0}", f.area.x, f.area.y, f.area.w, f.area.h)));
        }
        let Some(found) = found else { return };
        if seconds == 0.0 {
            // The first time: go there, and let the keyboard use it.
            let is_in_view = found.area.x >= view.x - 1.0;
            if is_in_view {
                let from_top = Rect { y: found.area.y - view.y + self.scroll.now(), ..found.area };
                self.scroll.show(view, from_top);
            }
            ui.focus(found.id);
        }
        let strength = (now / FADE).min((LONG - now) / FADE).clamp(0.0, 1.0);
        let ring = found.area.inset(-5.0);
        ui.inside(rect(view.x.min(found.area.x) - 8.0, view.y, ui.width, view.h), |ui| {
            light(ui.paint, ring.inset_by(-26.0, -22.0), SKY, 0.34 * strength);
            ui.paint.outline(ring, 11.0, 2.0, Ink::corner_to_corner(ring, &ACCENT.map(|(at, c)| (at, c.with(strength)))));
        });
    }
}

#[cfg(feature = "film")]
impl MainView {
    /// For tests: opens one of the things that can be found.
    pub(super) fn open_entry(&mut self, number: usize) {
        let Some(entry) = ALL.get(number) else { return println!("that's all") };
        self.go_to(entry.page);
        print!("{} / {} / {}", self.page.name(), entry.part, entry.name);
        self.is_for_quick = entry.part == QUICK;
        self.search.spot = Some((entry.control, 0.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(typed: &str) -> &'static str {
        find(typed).first().map_or("", |entry| entry.name)
    }

    #[test]
    fn finds_by_name() {
        assert_eq!(first("task man"), "Task Manager");
        assert_eq!(first("Folder sizes"), "Folder sizes");
        assert_eq!(first("ocean"), "Ocean");
        assert_eq!(first("  lyr  "), "Lyrics");
    }

    #[test]
    fn finds_by_other_words() {
        assert_eq!(first("spotify player"), "Show your song on the taskbar");
        assert_eq!(first("extensions"), "File endings");
        assert_eq!(first("context menu"), "Old right-click menu");
        assert_eq!(first("autostart"), "Start with Windows");
        assert_eq!(first("celsius"), "Degrees");
        assert!(find("colour").iter().all(|entry| plain(entry.name).contains("color")));
        assert!(find("mouse").iter().any(|entry| entry.page == Page::Cursors));
    }

    #[test]
    fn forgives_small_mistakes() {
        assert_eq!(first("wether"), "Weather");
        assert_eq!(first("calender"), "Calendar");
        assert_eq!(first("foldr sizes"), "Folder sizes");
        assert!(first("lyircs").to_lowercase().contains("lyrics"));
        assert!(find("transparancy").iter().any(|entry| entry.name == "Transparency"));
        assert!(find("qqqq").is_empty());
        assert!(find("   ").is_empty());
    }

    #[test]
    fn every_page_can_be_found() {
        for (page, name, ..) in Page::ALL {
            assert!(ALL.iter().any(|entry| entry.page == page), "nothing on {name}");
        }
        for (i, a) in ALL.iter().enumerate() {
            let twice = ALL[..i].iter().any(|b| (a.page.name(), a.part, a.name) == (b.page.name(), b.part, b.name));
            assert!(!twice, "{} is there twice", a.name);
        }
    }
}
