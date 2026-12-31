//! The song that's playing, on the taskbar. Clicks on its buttons go to GlowUI, which knows the player.

use crate::{glass, log, motion::{Light, Mover}, notes::{Look, MUSIC_CLICKED, Song, motion, music, side}, safely, windows::*};
use std::sync::{Arc, Mutex, atomic::{AtomicI64, Ordering::SeqCst}};
use windows_collections::IVector;
use windows_core::*;

/// What's playing now. Written before every drawing, because a look is only made of numbers.
pub static SONG: Mutex<Song> = Mutex::new(Song { title: String::new(), artist: String::new(), cover: String::new(), lyric: String::new() });
/// GlowUI's window for clicks
pub static TELL: AtomicI64 = AtomicI64::new(0);

const NAME: &str = "GlowUIMusic";
const COVER: f64 = 32.0;
const BUTTON: f64 = 28.0;
/// Between the parts
const SPACE: f64 = 8.0;
/// Around all of it
const EDGE: f64 = 10.0;

// The small bars that go up and down
const BARS: usize = 5;
const BAR: f64 = 3.0;
const BAR_SPACE: f64 = 2.0;
const BAR_HIGH: f64 = 16.0;
const ALL_BARS: f64 = BARS as f64 * (BAR + BAR_SPACE) - BAR_SPACE;
/// How each of them goes, and how many seconds that takes. Different times, so it never looks the same twice.
const DANCE: [(f64, [f64; 5]); BARS] = [
    (1.10, [0.35, 0.90, 0.45, 1.00, 0.35]),
    (0.85, [0.80, 0.30, 1.00, 0.50, 0.80]),
    (1.30, [0.50, 1.00, 0.40, 0.75, 0.50]),
    (0.95, [0.95, 0.45, 0.70, 0.25, 0.95]),
    (1.20, [0.30, 0.70, 0.35, 0.85, 0.30]),
];
const RESTING: f64 = 0.16;
/// How long the cover takes to go around once
const TURN: f64 = 9.0;
/// How fast words slide by that don't fit, in pixels for every second
const READING: f64 = 34.0;

/// One line of words. If it's too long, it can slide by.
struct Line {
    /// Cuts off what doesn't fit
    slot: StackPanel,
    text: TextBlock,
    /// The words once more, brighter, for the part that has been sung
    sung: Option<(TextBlock, Mover)>,
    light: Vec<Light>,
    mover: Option<Mover>,
    /// What slides now: the words, and how far
    sliding: Option<(String, i32)>,
    /// The words that have light around them now, how wide they are, and when they started
    lit: Option<(String, i32, i64, u32)>,
}

impl Line {
    fn new(text: TextBlock, slides: bool) -> Result<Self> {
        let slot = StackPanel::new()?;
        // From left to right, or it would tell the words how much room there is.
        slot.SetOrientation(if slides { Orientation::Horizontal } else { Orientation::Vertical })?;
        text.SetTextTrimming(if slides { TextTrimming::None } else { TextTrimming::CharacterEllipsis })?;
        let mover = safely("moving words", || Mover::new(&text));
        add(&slot, &text)?;
        Ok(Self { slot, text, sung: None, light: Vec::new(), mover, sliding: None, lit: None })
    }

    /// For what's being sung: the words fill up while they sing them, and there can be light around them.
    fn for_lyrics(text: TextBlock, sung: TextBlock, slides: bool, glows: bool) -> Result<Self> {
        let slot = StackPanel::new()?;
        slot.SetOrientation(if slides { Orientation::Horizontal } else { Orientation::Vertical })?;
        let all = Grid::new()?;
        let layers: IVector<UIElement> = all.cast::<IPanel>()?.Children()?.cast()?;
        let mut light = Vec::new();
        if glows {
            for blur in [22.0, 11.0, 5.0] {
                let behind = Border::new()?;
                layers.Append(&behind.cast::<UIElement>()?)?;
                light.extend(safely("the light behind the words", || Light::new(&behind, blur)));
            }
        }
        for words in [&text, &sung] {
            words.SetTextTrimming(if slides { TextTrimming::None } else { TextTrimming::CharacterEllipsis })?;
            layers.Append(&words.cast::<UIElement>()?)?;
        }
        add(&slot, &all)?;
        let mover = safely("moving words", || Mover::new(&all));
        let sung = safely("filling words", || Mover::new(&sung)).map(|mover| (sung, mover));
        Ok(Self { slot, text, sung, light, mover, sliding: None, lit: None })
    }

    /// Lights up the words while they're being sung.
    fn sing(&mut self, look: Look) -> Result<()> {
        let width = self.text.cast::<IFrameworkElement>()?.ActualWidth()?;
        let plays = look.music & music::PLAYS != 0;
        let started = if plays { look.tune.line_tick } else { -1 };
        let now = Some((self.text.Text()?, width as i32, started, look.tune.color));
        if self.lit == now {
            return Ok(());
        }
        let color = glass::color(0xFF000000 | look.tune.color, 1.0);
        for light in &self.light {
            light.follow(&self.text, color)?;
        }
        if let Some((_, mover)) = &self.sung {
            let length = look.tune.line_length as f64;
            let passed = ((unsafe { GetTickCount64() }) as i64 - look.tune.line_tick) as f64;
            match (length > 0.0, plays) {
                (true, true) if passed < length => mover.fill(width, passed.max(0.0) / length, Some((length - passed.max(0.0)) / 1000.0))?,
                (true, false) if passed < length && self.lit.is_some() => {} // it stops where it is
                _ => mover.fill(width, 1.0, None)?,
            }
        }
        self.lit = now;
        Ok(())
    }

    /// Only when it's different, or Windows would lay out the taskbar again for nothing.
    fn write(&mut self, words: &str, moves: bool) -> Result<()> {
        if self.text.Text()? == words {
            return Ok(());
        }
        self.text.SetText(words)?;
        if let Some((sung, mover)) = &self.sung {
            sung.SetText(words)?;
            mover.fill(4000.0, 0.0, None)?;
        }
        if let Some(mover) = &self.mover {
            self.sliding = None;
            mover.once("Translation.X", &[(1.0, 0.0)], 0.01, true)?;
            if moves {
                mover.once("Opacity", &[(0.0, 0.0), (1.0, 1.0)], 0.35, false)?;
                mover.once("Translation.Y", &[(0.0, 7.0), (1.0, 0.0)], 0.35, false)?;
            }
        }
        Ok(())
    }

    /// `sung_in` is how many seconds they sing it, if it's a line of lyrics.
    fn fit(&mut self, most: f64, sung_in: Option<f64>) -> Result<()> {
        let slot: IFrameworkElement = self.slot.cast()?;
        if (slot.MaxWidth()? - most).abs() > 0.5 {
            slot.SetMaxWidth(most)?;
        }
        if self.slot.Orientation()? != Orientation::Horizontal {
            return Ok(());
        }
        let width = self.text.cast::<IFrameworkElement>()?.ActualWidth()?;
        let too_long = (width - most).ceil();
        let wanted = (too_long > 1.0).then_some((self.text.Text()?, too_long as i32));
        let Some(mover) = self.mover.as_ref().filter(|_| wanted != self.sliding) else { return Ok(()) };
        if wanted.is_none() {
            mover.once("Translation.X", &[(1.0, 0.0)], 0.01, true)?;
        } else if let Some(seconds) = sung_in {
            // Stays with the word they're at.
            let (from, to) = (0.6 * most / width, 1.0 - 0.3 * most / width);
            mover.once("Translation.X", &[(0.0, 0.0), (from, 0.0), (to, -too_long), (1.0, -too_long)], seconds, true)?;
        } else {
            // Waits a moment at both ends, so you can read it.
            const WAIT: f64 = 2.0;
            let slide = too_long / READING;
            let all = 2.0 * (WAIT + slide);
            let steps = [(0.0, 0.0), (WAIT / all, 0.0), ((WAIT + slide) / all, -too_long), ((2.0 * WAIT + slide) / all, -too_long), (1.0, 0.0)];
            mover.repeat_evenly("Translation.X", &steps, all)?;
        }
        self.sliding = wanted;
        Ok(())
    }
}

pub struct Music {
    /// What the icons are in too
    holder: Panel,
    ours: StackPanel,
    cover: Option<(Border, String)>,
    words: Option<StackPanel>,
    title: Line,
    /// Or what's being sung
    artist: Line,
    bars: Vec<(Mover, Border)>,
    /// For the cover
    record: Option<Mover>,
    rings: Vec<(Mover, Border)>,
    /// How far the song is
    line: Option<(Mover, Border)>,
    pause: Option<TextBlock>,
    /// What the moving parts do now
    moves: Option<Look>,
    look: Look,
    /// Where it is now: from, to
    place: Option<(f64, f64)>,
}

impl Music {
    /// `like` is Windows' own text on the taskbar, so ours has the same color.
    pub fn new(icons: &FrameworkElement, like: Option<&TextBlock>, look: Look) -> Result<Self> {
        let holder: Panel = VisualTreeHelper::GetParent(icons)?.cast()?;
        let is_upright = is_upright(look);
        let has = |bit| look.music & bit != 0;
        let color = match like {
            Some(like) => like.Foreground()?,
            None => glass::solid(0xFFFFFFFF)?,
        };

        let ours = StackPanel::new()?;
        ours.SetOrientation(if is_upright { Orientation::Vertical } else { Orientation::Horizontal })?;
        ours.cast::<IStackPanel4>()?.SetSpacing(SPACE)?;
        let frame: IFrameworkElement = ours.cast()?;
        frame.SetName(NAME)?;
        let (across, along) = (HorizontalAlignment::Center, VerticalAlignment::Center);
        frame.SetHorizontalAlignment(if is_upright { across } else { HorizontalAlignment::Left })?;
        frame.SetVerticalAlignment(if is_upright { VerticalAlignment::Top } else { along })?;

        let text = |size: f64, weight: u16, opacity: f64| -> Result<TextBlock> {
            let text = TextBlock::new()?;
            text.SetFontSize(size)?;
            text.SetFontWeight(FontWeight { weight })?;
            text.SetForeground(&color)?;
            text.cast::<IUIElement>()?.SetOpacity(opacity)?;
            Ok(text)
        };
        let mut music = Self {
            holder,
            ours,
            cover: None,
            words: None,
            title: Line::new(text(12.0, 600, 1.0)?, has(music::SLIDES))?,
            artist: if has(music::LYRICS) {
                // A little bigger, because this is what you want to read.
                Line::for_lyrics(text(12.0, 600, 0.45)?, text(12.0, 600, 1.0)?, has(music::SLIDES), has(music::GLOW))?
            } else {
                Line::new(text(11.0, 400, 0.75)?, has(music::SLIDES))?
            },
            bars: Vec::new(),
            record: None,
            rings: Vec::new(),
            line: None,
            pause: None,
            moves: None,
            look,
            place: None,
        };

        if has(music::COVER) {
            let cover = Border::new()?;
            let frame: IFrameworkElement = cover.cast()?;
            frame.SetWidth(COVER)?;
            frame.SetHeight(COVER)?;
            let is_record = look.tune.motion == motion::RECORD;
            cover.SetCornerRadius(round(if is_record { COVER / 2.0 } else { 5.0 }))?;
            // The rings of light are behind it.
            let both = Grid::new()?;
            let layers: IVector<UIElement> = both.cast::<IPanel>()?.Children()?.cast()?;
            if look.tune.motion == motion::PULSE {
                for _ in 0..2 {
                    let ring = Border::new()?;
                    ring.SetCornerRadius(round(7.0))?;
                    layers.Append(&ring.cast::<UIElement>()?)?;
                    let mover = Mover::new(&ring)?;
                    mover.around(COVER / 2.0, COVER / 2.0)?;
                    mover.see(0.0)?;
                    music.rings.push((mover, ring));
                }
            }
            if is_record {
                let hole = Border::new()?;
                let frame: IFrameworkElement = hole.cast()?;
                frame.SetWidth(7.0)?;
                frame.SetHeight(7.0)?;
                frame.SetHorizontalAlignment(HorizontalAlignment::Center)?;
                frame.SetVerticalAlignment(VerticalAlignment::Center)?;
                hole.SetCornerRadius(round(3.5))?;
                hole.SetBackground(&glass::solid(0xF0101216)?)?;
                cover.SetChild(&hole.cast::<UIElement>()?)?;
            }
            let mover = Mover::new(&cover)?;
            mover.around(COVER / 2.0, COVER / 2.0)?;
            music.record = Some(mover);
            layers.Append(&cover.cast::<UIElement>()?)?;
            both.cast::<IFrameworkElement>()?.SetVerticalAlignment(VerticalAlignment::Center)?;
            add(&music.ours, &both)?;
            music.cover = Some((cover, String::new()));
        }
        if !is_upright {
            let words = StackPanel::new()?;
            words.cast::<IFrameworkElement>()?.SetVerticalAlignment(VerticalAlignment::Center)?;
            words.cast::<IUIElement>()?.SetIsHitTestVisible(false)?;
            add(&words, &music.title.slot)?;
            if has(music::ARTIST) || has(music::LYRICS) {
                add(&words, &music.artist.slot)?;
            }
            if has(music::LINE) {
                let (track, fill) = (Border::new()?, Border::new()?);
                for part in [&track, &fill] {
                    part.cast::<IFrameworkElement>()?.SetHeight(2.0)?;
                    part.SetCornerRadius(round(1.0))?;
                }
                track.SetBackground(&glass::solid(0x38FFFFFF)?)?;
                track.SetChild(&fill.cast::<UIElement>()?)?;
                track.cast::<IFrameworkElement>()?.SetMargin(Thickness { top: 3.0, ..Default::default() })?;
                add(&words, &track)?;
                let mover = Mover::new(&fill)?;
                mover.grow(0.0, 1.0)?;
                music.line = Some((mover, fill));
            }
            add(&music.ours, &words)?;
            music.words = Some(words);
        }
        if look.tune.motion == motion::BARS {
            let row = StackPanel::new()?;
            row.SetOrientation(Orientation::Horizontal)?;
            row.cast::<IStackPanel4>()?.SetSpacing(BAR_SPACE)?;
            row.cast::<IUIElement>()?.SetIsHitTestVisible(false)?;
            let frame: IFrameworkElement = row.cast()?;
            frame.SetHorizontalAlignment(HorizontalAlignment::Center)?;
            frame.SetVerticalAlignment(VerticalAlignment::Center)?;
            for _ in 0..BARS {
                let bar = Border::new()?;
                let frame: IFrameworkElement = bar.cast()?;
                frame.SetWidth(BAR)?;
                frame.SetHeight(BAR_HIGH)?;
                bar.SetCornerRadius(round(BAR / 2.0))?;
                add(&row, &bar)?;
                let mover = Mover::new(&bar)?;
                mover.around(BAR / 2.0, BAR_HIGH)?;
                mover.grow(1.0, RESTING)?;
                music.bars.push((mover, bar));
            }
            add(&music.ours, &row)?;
        }
        if has(music::BUTTONS) {
            let row = StackPanel::new()?;
            row.SetOrientation(if is_upright { Orientation::Vertical } else { Orientation::Horizontal })?;
            row.cast::<IFrameworkElement>()?.SetVerticalAlignment(VerticalAlignment::Center)?;
            for (which, (icon, name)) in [("\u{E892}", "Back"), ("\u{E769}", "Pause or play"), ("\u{E893}", "Next")].into_iter().enumerate() {
                let sign = text(if which == 1 { 14.0 } else { 12.0 }, 400, 1.0)?;
                sign.SetFontFamily(&FontFamily::CreateInstanceWithName("Segoe Fluent Icons")?)?;
                sign.SetText(icon)?;
                let frame: IFrameworkElement = sign.cast()?;
                frame.SetHorizontalAlignment(HorizontalAlignment::Center)?;
                frame.SetVerticalAlignment(VerticalAlignment::Center)?;
                add(&row, &button(&sign, which, name)?)?;
                if which == 1 {
                    music.pause = Some(sign);
                }
            }
            add(&music.ours, &row)?;
        }
        music.refresh(look)?;

        let children: IVector<UIElement> = music.holder.Children()?.cast()?;
        // An older helper may have left one.
        for i in (0..children.Size()?).rev() {
            if children.GetAt(i)?.cast::<IFrameworkElement>()?.Name()? == NAME {
                children.RemoveAt(i)?;
            }
        }
        children.Append(&music.ours.cast::<UIElement>()?)?;
        Ok(music)
    }

    /// True if only the song is different, so the pieces can stay.
    pub fn fits(&self, look: Look) -> bool {
        let parts = |l: Look| (l.music & !music::PLAYS & !music::AT_END, is_upright(l), l.tune.motion);
        parts(self.look) == parts(look)
    }

    /// Shows the song that plays now.
    pub fn refresh(&mut self, look: Look) -> Result<()> {
        self.look = look;
        let song = SONG.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let moves = look.tune.motion != motion::NONE;
        self.title.write(&song.title, moves)?;
        self.artist.write(if look.music & music::LYRICS != 0 { &song.lyric } else { &song.artist }, moves)?;
        safely("moving with the song", || self.dance());
        if let Some(pause) = &self.pause {
            write(pause, if look.music & music::PLAYS != 0 { "\u{E769}" } else { "\u{E768}" })?;
        }
        if let Some((frame, shown)) = &mut self.cover
            && (*shown != song.cover || song.cover.is_empty())
        {
            let picture = if song.cover.is_empty() { None } else { safely("the cover", || picture(&song.cover)) };
            frame.SetBackground(&match picture {
                Some(picture) => picture,
                None => glass::gradient(&[(0.0, glass::color(0xFF3FC0FF, 1.0)), (1.0, glass::color(0xFF7A4BFF, 1.0))], Point { x: 1.0, y: 1.0 })?,
            })?;
            let is_first = shown.is_empty();
            *shown = song.cover;
            if moves && !is_first && let Some(mover) = &self.record {
                mover.once("Opacity", &[(0.0, 0.0), (1.0, 1.0)], 0.4, false)?;
                for side in ["Scale.X", "Scale.Y"] {
                    mover.once(side, &[(0.0, 0.6), (0.6, 1.08), (1.0, 1.0)], 0.5, false)?;
                }
            }
        }
        Ok(())
    }

    /// Starts or stops everything that moves.
    fn dance(&mut self) -> Result<()> {
        let look = self.look;
        let part = |l: Look| (l.music & music::PLAYS, l.tune);
        if self.moves.is_some_and(|before| part(before) == part(look)) {
            return Ok(());
        }
        let before = self.moves.replace(look);
        let plays = look.music & music::PLAYS != 0;
        if before.is_none_or(|before| before.tune.color != look.tune.color) {
            let color = 0xFF000000 | look.tune.color;
            let paint = glass::gradient(&[(0.0, glass::color(lighter(color), 1.0)), (1.0, glass::color(color, 1.0))], Point { x: 0.0, y: 1.0 })?;
            let parts = self.bars.iter().chain(&self.rings).chain(&self.line);
            parts.into_iter().try_for_each(|(_, part)| part.SetBackground(&paint))?;
        }
        if before.is_none_or(|before| before.music & music::PLAYS != look.music & music::PLAYS) {
            for (i, (mover, _)) in self.bars.iter().enumerate() {
                let (seconds, steps) = DANCE[i % DANCE.len()];
                if plays {
                    let steps: Vec<_> = steps.iter().enumerate().map(|(i, high)| (i as f64 / 4.0, *high)).collect();
                    mover.repeat("Scale.Y", &steps, seconds, 0.0)?;
                } else {
                    mover.once("Scale.Y", &[(1.0, RESTING)], 0.3, false)?;
                }
            }
            for (i, (mover, _)) in self.rings.iter().enumerate() {
                const SECONDS: f64 = 2.4;
                if plays {
                    let wait = i as f64 * SECONDS / 2.0;
                    mover.repeat("Opacity", &[(0.0, 0.95), (0.6, 0.45), (1.0, 0.0)], SECONDS, wait)?;
                    for side in ["Scale.X", "Scale.Y"] {
                        mover.repeat(side, &[(0.0, 0.9), (1.0, 1.4)], SECONDS, wait)?;
                    }
                } else {
                    mover.see(0.0)?;
                }
            }
            if look.tune.motion == motion::RECORD && let Some(record) = &self.record {
                if plays { record.spin(TURN)? } else { record.stop("RotationAngleInDegrees")? }
            }
        }
        if let Some((mover, _)) = &self.line {
            let tune = look.tune;
            let passed = if plays { (unsafe { GetTickCount64() }) as i64 - tune.tick } else { 0 };
            let at = (tune.at as i64 + passed).clamp(0, tune.length.max(0) as i64) as f64;
            let length = tune.length as f64;
            if length <= 0.0 {
                mover.grow(0.0, 1.0)?;
            } else if plays && at < length {
                mover.once("Scale.X", &[(0.0, at / length), (1.0, 1.0)], (length - at) / 1000.0, true)?;
            } else {
                mover.grow(at / length, 1.0)?;
            }
        }
        Ok(())
    }

    /// False once Windows has thrown away what it was in.
    pub fn is_there(&self) -> bool {
        VisualTreeHelper::GetParent(&self.ours).is_ok() && VisualTreeHelper::GetParent(&self.holder).is_ok()
    }

    /// Puts it in the first free place, or the last one. `taken` are the icons and the corner, from left to right.
    /// Returns where it is, so there can be glass behind it.
    pub fn arrange(&mut self, taken: &[(f64, f64)], (first, last): (f64, f64)) -> Result<Option<(f64, f64)>> {
        let is_upright = is_upright(self.look);
        let has = |bit| self.look.music & bit != 0;
        let mut fixed = 2.0 * EDGE;
        let mut parts = 0;
        let bars = if is_upright { BAR_HIGH } else { ALL_BARS };
        for (is_on, size) in [(has(music::COVER), COVER), (has(music::BUTTONS), 3.0 * BUTTON), (!self.bars.is_empty(), bars)] {
            if is_on {
                fixed += size;
                parts += 1;
            }
        }
        fixed += SPACE * (parts + self.words.is_some() as i32 - 1).max(0) as f64;

        // How wide the words want to be is only known after Windows has measured them.
        let words = if self.words.is_some() { self.look.music_width as f64 } else { 0.0 };
        let mut free: Vec<(f64, f64)> = Vec::new();
        let mut from = first;
        for &(start, end) in taken {
            if start - from > 0.0 {
                free.push((from, start));
            }
            from = from.max(end);
        }
        if last > from {
            free.push((from, last));
        }
        let least = fixed + if self.words.is_some() { 40.0 } else { 0.0 };
        let mut good = free.iter().copied().filter(|(a, b)| b - a >= least);
        let chosen = if has(music::AT_END) { good.next_back() } else { good.next() };

        let element: IUIElement = self.ours.cast()?;
        let Some((a, b)) = chosen else {
            self.place = None;
            return show(&element, false).map(|_| None);
        };
        show(&element, true)?;
        if let Some(panel) = &self.words {
            let most = words.min(b - a - fixed);
            let sings = has(music::LYRICS);
            let length = self.look.tune.line_length as f64 / 1000.0;
            self.title.fit(most, None)?;
            self.artist.fit(most, sings.then_some(if length > 0.0 { length } else { 4.0 }))?;
            if sings {
                self.artist.sing(self.look)?;
            }
            // Lyrics are different every few seconds. The buttons shouldn't jump around each time.
            let panel: IFrameworkElement = panel.cast()?;
            let wide = if sings || self.line.is_some() { most } else { f64::NAN };
            let now = panel.Width()?;
            if now.is_nan() != wide.is_nan() || (now - wide).abs() > 0.5 {
                panel.SetWidth(wide)?;
            }
        }
        let frame: IFrameworkElement = self.ours.cast()?;
        let size = if is_upright { frame.ActualHeight()? } else { frame.ActualWidth()? };
        let at = if has(music::AT_END) { b - EDGE - size } else { a + EDGE };
        let place = (at - EDGE, at + size + EDGE);
        if self.place.is_none_or(|old| (old.0 - place.0).abs() > 0.5 || (old.1 - place.1).abs() > 0.5) {
            let margin = if is_upright { Thickness { top: at, ..Default::default() } } else { Thickness { left: at, ..Default::default() } };
            frame.SetMargin(margin)?;
            log!("the song is at {place:?}");
            self.place = Some(place);
        }
        Ok((size > 1.0).then_some(place))
    }

    pub fn remove(self) -> Result<()> {
        let children: IVector<UIElement> = self.holder.Children()?.cast()?;
        let mut at = 0;
        if children.IndexOf(&self.ours.cast::<UIElement>()?, &mut at)? {
            children.RemoveAt(at)?;
        }
        Ok(())
    }
}

fn is_upright(look: Look) -> bool {
    look.side == side::LEFT || look.side == side::RIGHT
}

fn round(corner: f64) -> CornerRadius {
    CornerRadius { top_left: corner, top_right: corner, bottom_right: corner, bottom_left: corner }
}

fn add(to: &StackPanel, what: &impl Interface) -> Result<()> {
    to.cast::<IPanel>()?.Children()?.cast::<IVector<UIElement>>()?.Append(&what.cast::<UIElement>()?)
}

fn lighter(color: u32) -> u32 {
    let part = |shift: u32| {
        let part = (color >> shift) & 255;
        (part + (255 - part) * 2 / 5) << shift
    };
    0xFF000000 | part(16) | part(8) | part(0)
}

fn write(text: &TextBlock, words: &str) -> Result<()> {
    if text.Text()? != words { text.SetText(words) } else { Ok(()) }
}

fn show(element: &IUIElement, is_on: bool) -> Result<()> {
    let wanted = if is_on { 1.0 } else { 0.0 };
    if element.Opacity()? != wanted {
        element.SetOpacity(wanted)?;
        element.SetIsHitTestVisible(is_on)?;
    }
    Ok(())
}

fn picture(path: &str) -> Result<Brush> {
    let address = Uri::CreateUri(&format!("file:///{}", path.replace('\\', "/").replace('%', "%25").replace('#', "%23").replace(' ', "%20")))?;
    let picture = BitmapImage::CreateInstanceWithUriSource(&address)?;
    let brush = ImageBrush::new()?;
    brush.SetImageSource(&picture.cast::<ImageSource>()?)?;
    brush.cast()
}

fn button(sign: &TextBlock, which: usize, name: &str) -> Result<Border> {
    let button = Border::new()?;
    let frame: IFrameworkElement = button.cast()?;
    frame.SetWidth(BUTTON)?;
    frame.SetHeight(BUTTON)?;
    button.SetCornerRadius(round(5.0))?;
    button.SetChild(&sign.cast::<UIElement>()?)?;
    // Without any background, clicks next to the sign would go to the taskbar.
    const NORMAL: u32 = 0x00FFFFFF;
    const OVER: u32 = 0x26FFFFFF;
    button.SetBackground(&glass::solid(NORMAL)?)?;
    AutomationProperties::SetName(&button.cast::<DependencyObject>()?, name)?;
    let element: IUIElement = button.cast()?;
    let paint = |button: Ref<IInspectable>, color: u32| -> Result<()> { button.ok()?.cast::<Border>()?.SetBackground(&glass::solid(color)?) };
    // It gets a little smaller while you press it.
    let mover = Mover::new(sign)?;
    mover.around(sign.FontSize()? / 2.0, sign.FontSize()? / 2.0)?;
    let mover = Arc::new(mover);
    let press = move |to: f64| {
        for side in ["Scale.X", "Scale.Y"] {
            let _ = mover.once(side, if to < 1.0 { &[(1.0, 0.75)] } else { &[(0.5, 1.15), (1.0, 1.0)] }, if to < 1.0 { 0.08 } else { 0.25 }, false);
        }
    };
    let (down, up) = (press.clone(), press.clone());
    // These live as long as the button does.
    element.PointerEntered(move |button, _| _ = paint(button, OVER))?.into_token();
    element
        .PointerExited(move |button, _| {
            press(1.0);
            _ = paint(button, NORMAL)
        })?
        .into_token();
    element.PointerPressed(move |_, _| down(0.0))?.into_token();
    element.PointerReleased(move |_, _| up(1.0))?.into_token();
    element
        .Tapped(move |_, event| {
            if let Some(event) = event.as_ref() {
                let _ = event.SetHandled(true);
            }
            unsafe { _ = PostMessageW(TELL.load(SeqCst) as _, MUSIC_CLICKED, which as _, 0) };
        })?
        .into_token();
    Ok(button)
}
