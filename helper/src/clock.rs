//! Our own clock, drawn inside Windows' clock button. The button itself stays, so a click still opens the calendar.

use crate::{glass, notes::{Face, Look, clock, ink, option, side}, safely, windows::*, xaml};
use windows_collections::IVector;
use windows_core::*;

const SEMIBOLD: u16 = 600;
const BOLD: u16 = 700;

/// The gradient from GlowUI's logo.
const GLOW: [(f64, u32); 3] = [(0.0, 0xFF5CF0FF), (0.5, 0xFF2FA8FF), (1.0, 0xFF6F7BFF)];

pub struct Clock {
    /// What both clocks are in
    holder: Panel,
    /// Windows' own clock
    windows: FrameworkElement,
    ours: StackPanel,
    shown: Vec<(TextBlock, Shows)>,
    face: Face,
    watch: Option<(IDependencyObject2, i64)>,
    ticking: Option<(DispatcherTimer, EventRevoker)>,
}

/// What one line of text shows.
#[derive(Clone, Copy, PartialEq)]
enum Shows {
    Time { seconds: bool, marker: bool },
    Hours,
    Minutes,
    Seconds,
    Date(&'static str),
}

impl Clock {
    pub fn new(corner: &FrameworkElement, look: Look) -> Result<Self> {
        let windows = xaml::find_named(corner, 16, "DateTimeStackPanel").ok_or_else(Error::empty)?;
        let holder: Panel = VisualTreeHelper::GetParent(&windows)?.cast()?;
        let time = xaml::find_named(&windows, 2, "TimeInnerTextBlock").ok_or_else(Error::empty)?;

        let mut clock = Self { holder, windows, ours: StackPanel::new()?, shown: Vec::new(), face: look.face, watch: None, ticking: None };
        clock.fill(look, &time.cast()?)?;
        clock.refresh();

        let ours: FrameworkElement = clock.ours.cast()?;
        ours.SetName("GlowUIClock")?;
        ours.SetVerticalAlignment(VerticalAlignment::Center)?;
        ours.SetHorizontalAlignment(HorizontalAlignment::Center)?;
        clock.holder.Children()?.cast::<IVector<UIElement>>()?.Append(&ours.cast::<UIElement>()?)?;
        clock.windows.cast::<IUIElement>()?.SetVisibility(Visibility::Collapsed)?;

        // Windows changes its own text at the right moment, also after sleep or a new time zone. That's our sign too.
        let texts: Vec<_> = clock.shown.iter().map(|(text, shows)| (text.clone(), *shows)).collect();
        let face = look.face;
        let update = move || texts.iter().for_each(|(text, shows)| show(text, *shows, &face));
        let seconds = look.options & option::SECONDS != 0;
        let watched: IDependencyObject2 = time.cast()?;
        let changed = update.clone();
        let token = watched.RegisterPropertyChangedCallback(&TextBlock::TextProperty()?, &DependencyPropertyChangedCallback::new(move |_, _| changed()))?;
        clock.watch = Some((watched, token));

        if seconds {
            let timer = DispatcherTimer::new()?;
            timer.SetInterval(until_next_second())?;
            let again = timer.clone();
            let tick = timer.Tick(move |_, _| {
                update();
                safely("the next second", || again.SetInterval(until_next_second()));
            })?;
            timer.Start()?;
            clock.ticking = Some((timer, tick));
        }
        Ok(clock)
    }

    fn fill(&mut self, look: Look, windows_text: &TextBlock) -> Result<()> {
        let has = |bit| look.options & bit != 0;
        let (seconds, date) = (has(option::SECONDS), !has(option::NO_DATE));
        let face = self.face;
        let is_upright = look.side == side::LEFT || look.side == side::RIGHT;
        let normal = windows_text.Foreground()?;
        let to = Point { x: 1.0, y: 0.35 };
        let bright = match face.ink {
            ink::GLOW => glass::gradient(&GLOW.map(|(at, argb)| (at, glass::color(argb, 1.0))), to)?,
            ink::OWN => glass::solid(0xFF000000 | face.color)?,
            ink::TWO => glass::gradient(&[(0.0, face.color), (1.0, face.color2)].map(|(at, color)| (at, glass::color(0xFF000000 | color, 1.0))), to)?,
            _ => normal.clone(),
        };
        let less = if has(option::DATE_TOO) { &bright } else { &normal };
        let font = face.font().map(|name| FontFamily::CreateInstanceWithName(name)).transpose()?;
        // The chosen way to write the date. There's no room for a long one on a taskbar at the side.
        let day = |usual: &'static str| Shows::Date(face.date().filter(|_| !is_upright).unwrap_or(usual));
        let mut add = |to: &StackPanel, shows: Shows, size: f64, weight: u16, is_time: bool| -> Result<TextBlock> {
            let text = TextBlock::new()?;
            text.SetFontSize(face.size(size))?;
            text.SetFontWeight(FontWeight { weight: if is_time { face.weight(weight) } else { weight } })?;
            text.SetForeground(if is_time { &bright } else { less })?;
            if let Some(font) = &font {
                text.SetFontFamily(font)?;
                // Handwriting is very tall, and two lines of it wouldn't fit.
                text.SetLineStackingStrategy(LineStackingStrategy::BlockLineHeight)?;
                text.SetLineHeight(face.size(size) * 1.33)?;
            }
            text.cast::<IUIElement>()?.SetOpacity(if is_time { 1.0 } else { 0.82 })?;
            text.cast::<IFrameworkElement>()?.SetVerticalAlignment(VerticalAlignment::Center)?;
            to.cast::<IPanel>()?.Children()?.cast::<IVector<UIElement>>()?.Append(&text.cast::<UIElement>()?)?;
            self.shown.push((text.clone(), shows));
            Ok(text)
        };
        let ours = self.ours.clone();
        let margin = |left, right| Thickness { left, top: 0.0, right, bottom: 0.0 };
        let frame: IFrameworkElement = ours.cast()?;
        frame.SetMargin(margin(4.0, 4.0))?;
        let time = Shows::Time { seconds, marker: true };

        match look.clock {
            // Hours above minutes on a taskbar at the side, because it's too narrow for both
            clock::BIG if is_upright => {
                for shows in [Shows::Hours, Shows::Minutes] {
                    add(&ours, shows, 20.0, SEMIBOLD, true)?.SetTextAlignment(TextAlignment::Center)?;
                }
                if seconds {
                    add(&ours, Shows::Seconds, 13.0, SEMIBOLD, true)?.SetTextAlignment(TextAlignment::Center)?;
                }
                if date {
                    add(&ours, Shows::Date("ddd d"), 10.5, SEMIBOLD, false)?.SetTextAlignment(TextAlignment::Center)?;
                }
                frame.SetMargin(margin(0.0, 0.0))
            }
            clock::BIG => {
                ours.SetOrientation(Orientation::Horizontal)?;
                ours.cast::<IStackPanel4>()?.SetSpacing(9.0)?;
                add(&ours, Shows::Time { seconds, marker: false }, 24.0, SEMIBOLD, true)?;
                if date {
                    let lines = StackPanel::new()?;
                    lines.cast::<IFrameworkElement>()?.SetVerticalAlignment(VerticalAlignment::Center)?;
                    ours.cast::<IPanel>()?.Children()?.cast::<IVector<UIElement>>()?.Append(&lines.cast::<UIElement>()?)?;
                    if face.date().is_some() {
                        add(&lines, day(""), 12.0, SEMIBOLD, false)?;
                    } else {
                        add(&lines, Shows::Date("dddd"), 11.0, SEMIBOLD, false)?;
                        add(&lines, Shows::Date("d MMM"), 11.0, SEMIBOLD, false)?;
                    }
                }
                Ok(())
            }
            clock::ONE_LINE if !is_upright => {
                ours.SetOrientation(Orientation::Horizontal)?;
                ours.cast::<IStackPanel4>()?.SetSpacing(8.0)?;
                if date {
                    add(&ours, day("ddd d MMM"), 13.0, 400, false)?;
                }
                add(&ours, time, 13.0, SEMIBOLD, true)?;
                Ok(())
            }
            clock::WINDOWS => {
                let side = if is_upright { TextAlignment::Center } else { TextAlignment::Right };
                add(&ours, time, 12.0, 400, true)?.SetTextAlignment(side)?;
                if date {
                    let text = add(&ours, day(""), 12.0, 400, false)?;
                    text.SetTextAlignment(side)?;
                    text.cast::<IUIElement>()?.SetOpacity(1.0)?;
                }
                Ok(())
            }
            // Bold, and one line on a narrow taskbar
            _ => {
                let side = if is_upright { TextAlignment::Center } else { TextAlignment::Right };
                add(&ours, time, if is_upright && seconds { 11.0 } else { 14.0 }, BOLD, true)?.SetTextAlignment(side)?;
                if date {
                    add(&ours, day(if is_upright { "d MMM" } else { "ddd d MMM" }), 11.5, 400, false)?.SetTextAlignment(side)?;
                }
                Ok(())
            }
        }
    }

    fn refresh(&self) {
        self.shown.iter().for_each(|(text, shows)| show(text, *shows, &self.face));
    }

    /// False once Windows has thrown away the button our clock was in.
    pub fn is_there(&self) -> bool {
        VisualTreeHelper::GetParent(&self.ours).is_ok()
            && xaml::children(&self.holder).any(|e| e.cast::<StackPanel>().is_ok_and(|e| e == self.ours))
            && VisualTreeHelper::GetParent(&self.holder).is_ok()
    }

    pub fn remove(mut self) -> Result<()> {
        if let Some((timer, tick)) = self.ticking.take() {
            let _ = timer.Stop();
            drop(tick);
        }
        if let Some((watched, token)) = self.watch.take() {
            let _ = watched.UnregisterPropertyChangedCallback(&TextBlock::TextProperty()?, token);
        }
        let children: IVector<UIElement> = self.holder.Children()?.cast()?;
        let mut at = 0;
        if children.IndexOf(&self.ours.cast::<UIElement>()?, &mut at)? {
            children.RemoveAt(at)?;
        }
        self.windows.cast::<IDependencyObject>()?.ClearValue(&UIElement::VisibilityProperty()?)
    }
}

fn show(text: &TextBlock, shows: Shows, face: &Face) {
    let new = write(shows, face);
    if text.Text().is_ok_and(|old| old != new) {
        let _ = text.SetText(&new);
    }
}

fn until_next_second() -> windows_time::TimeSpan {
    let mut now = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut now) };
    windows_time::TimeSpan { duration: (1005 - now.wMilliseconds as i64) * 10_000 }
}

/// Writes the time or date the way Windows is set up to: 24 hours or AM and PM, and in the user's language.
fn write(shows: Shows, face: &Face) -> String {
    const NO_SECONDS: u32 = 2;
    const NO_MARKER: u32 = 4;
    const SHORT_DATE: u32 = 1;
    let time = |seconds: bool, marker: bool| {
        let mut text = [0u16; 80];
        let own = face.time(seconds, marker).map(HSTRING::from);
        // Windows wants either your own way to write it, or the options.
        let options = match own {
            Some(_) => 0,
            None => NO_SECONDS * !seconds as u32 + NO_MARKER * !marker as u32,
        };
        let format = own.as_ref().map_or(PCWSTR::null(), |own| PCWSTR(own.as_ptr()));
        let length = unsafe { GetTimeFormatEx(PCWSTR::null(), options, core::ptr::null(), format, PWSTR(text.as_mut_ptr()), 80) };
        String::from_utf16_lossy(&text[..(length.max(1) - 1) as usize])
    };
    let part = |at: usize| time(true, false).split(|c: char| !c.is_ascii_digit()).nth(at).unwrap_or_default().to_string();
    match shows {
        Shows::Time { seconds, marker } => time(seconds, marker).trim().to_string(),
        Shows::Hours => part(0),
        Shows::Minutes => part(1),
        Shows::Seconds => part(2),
        Shows::Date(format) => {
            let mut text = [0u16; 80];
            let wide = HSTRING::from(format);
            let (options, format) = if format.is_empty() { (SHORT_DATE, PCWSTR::null()) } else { (0, PCWSTR(wide.as_ptr())) };
            let length = unsafe { GetDateFormatEx(PCWSTR::null(), options, core::ptr::null(), format, PWSTR(text.as_mut_ptr()), 80, PCWSTR::null()) };
            String::from_utf16_lossy(&text[..(length.max(1) - 1) as usize])
        }
    }
}
