//! The buttons and the volume bar in quick settings. Windows gives their colors names, and looks those up again when the
//! theme changes. So each button gets colors of its own with the same names, and the normal ones come back by taking
//! those away again.

use crate::{log, notes::{Quick, off}, safely, shade::{self, Rgb}, windows::*, xaml::{self, Changed}};
use std::cell::RefCell;
use windows_collections::{IMap, IVector};
use windows_core::*;

/// The panel that has them. The one with the song next to it is left alone.
const REGION: &str = "ControlCenterRegion";
const DEEPEST: usize = 48;

/// A button or a slider that has our colors.
struct Dressed {
    element: Weak<FrameworkElement>,
    look: Quick,
    is_light: bool,
    /// The names we added, and what was there
    names: Vec<(String, Option<IInspectable>)>,
    changed: Vec<Changed>,
}

thread_local! {
    static DRESSED: RefCell<Vec<Dressed>> = const { RefCell::new(Vec::new()) };
}

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Whole,
    /// Some buttons have two halves: the left one switches, and the right one shows more.
    Left,
    Right,
}

pub fn draw(panel: &FrameworkElement, look: Quick) -> Result<()> {
    if xaml::name(panel) != REGION {
        return Ok(());
    }
    if look == Quick::default() {
        for dressed in DRESSED.with_borrow_mut(std::mem::take) {
            safely("the normal buttons", || undress(dressed, true));
        }
        return Ok(());
    }
    DRESSED.with_borrow_mut(|all| all.retain(|d| d.element.upgrade().is_some()));
    let mut found = Vec::new();
    collect(panel, 0, &mut found);
    log!("quick settings: {} buttons and sliders", found.len());
    for element in found {
        safely("a button in quick settings", || dress(&element, look));
    }
    Ok(())
}

/// Windows just made this one. Before you see it, it gets the right colors.
pub fn came(element: &FrameworkElement, look: Quick) -> Result<()> {
    if look != Quick::default() && is_in_region(element) { dress(element, look) } else { Ok(()) }
}

pub fn is_button(kind: &str) -> bool {
    kind.ends_with("ToggleButton")
}

pub fn is_slider(kind: &str) -> bool {
    kind.ends_with("Slider")
}

fn is_in_region(element: &FrameworkElement) -> bool {
    let mut up: Option<DependencyObject> = element.cast().ok();
    for _ in 0..DEEPEST {
        up = up.and_then(|e| VisualTreeHelper::GetParent(&e).ok());
        match up.as_ref().and_then(|e| e.cast::<FrameworkElement>().ok()) {
            Some(e) if xaml::name(&e) == REGION => return true,
            _ if up.is_none() => return false,
            _ => {}
        }
    }
    false
}

fn collect(from: &FrameworkElement, depth: usize, found: &mut Vec<FrameworkElement>) {
    if depth > DEEPEST {
        return;
    }
    for child in xaml::children(from) {
        let kind = xaml::kind(&child);
        if is_button(&kind) || is_slider(&kind) {
            found.push(child);
        } else {
            collect(&child, depth + 1, found);
        }
    }
}

fn dress(element: &FrameworkElement, look: Quick) -> Result<()> {
    let is_light = element.cast::<IFrameworkElement6>()?.ActualTheme()? == ElementTheme::Light;
    let before = DRESSED.with_borrow_mut(|all| {
        let at = all.iter().position(|d| d.element.upgrade().as_ref() == Some(element))?;
        if all[at].look == look && all[at].is_light == is_light { Some(None) } else { Some(Some(all.swap_remove(at))) }
    });
    match before {
        Some(None) => return Ok(()), // it has them already
        Some(Some(old)) => undress(old, false)?,
        None => {}
    }

    let mut dressed = Dressed { element: element.downgrade()?, look, is_light, names: Vec::new(), changed: Vec::new() };
    let kind = xaml::kind(element);
    let colors = if is_slider(&kind) {
        safely("the volume bar", || thicken(element, &look, &mut dressed.changed));
        slider_colors(&look, is_light)?
    } else {
        let part = round(element, &look, &mut dressed.changed)?;
        button_colors(&look, is_light, part)?
    };
    let resources: IMap<IInspectable, IInspectable> = element.cast::<IFrameworkElement>()?.Resources()?.cast()?;
    for (name, color) in colors {
        let key = PropertyValue::CreateString(&name)?;
        let there = if resources.HasKey(&key)? { resources.Lookup(&key).ok() } else { None };
        resources.Insert(&key, &color.cast::<IInspectable>()?)?;
        dressed.names.push((name, there));
    }
    DRESSED.with_borrow_mut(|all| all.push(dressed));
    look_again(element)
}

fn undress(dressed: Dressed, for_good: bool) -> Result<()> {
    let Some(element) = dressed.element.upgrade() else { return Ok(()) };
    let resources: IMap<IInspectable, IInspectable> = element.cast::<IFrameworkElement>()?.Resources()?.cast()?;
    for (name, there) in dressed.names {
        let key = PropertyValue::CreateString(&name)?;
        match there {
            Some(there) => _ = resources.Insert(&key, &there)?,
            None => resources.Remove(&key)?,
        }
    }
    for changed in dressed.changed {
        safely("the normal shape", || changed.undo());
    }
    if for_good { look_again(&element) } else { Ok(()) }
}

/// Windows only looks up the colors again when the theme changes, so it changes for a moment. Nobody sees that, because
/// it's back before Windows draws anything.
fn look_again(element: &FrameworkElement) -> Result<()> {
    let now = element.cast::<IFrameworkElement6>()?.ActualTheme()?;
    let theme = Changed::new(element, FrameworkElement::RequestedThemeProperty()?)?;
    let element: IFrameworkElement2 = element.cast()?;
    element.SetRequestedTheme(if now == ElementTheme::Light { ElementTheme::Dark } else { ElementTheme::Light })?;
    element.SetRequestedTheme(now)?;
    theme.undo()
}

// ---- Shapes ----

fn round(element: &FrameworkElement, look: &Quick, changed: &mut Vec<Changed>) -> Result<Part> {
    const USUAL_HEIGHT: f64 = 48.0;
    let control: IControl7 = element.cast()?;
    let now = control.CornerRadius()?;
    let part = match (now.top_left > 0.0, now.top_right > 0.0) {
        (true, false) => Part::Left,
        (false, true) => Part::Right,
        _ => Part::Whole,
    };
    let high = element.ActualHeight().ok().filter(|h| *h > 1.0).unwrap_or(USUAL_HEIGHT);
    if let Some(round) = shade::tile_round(look, high) {
        let (left, right) = (if part == Part::Right { 0.0 } else { round }, if part == Part::Left { 0.0 } else { round });
        changed.push(Changed::new(element, Control::CornerRadiusProperty()?)?);
        control.SetCornerRadius(CornerRadius { top_left: left, top_right: right, bottom_right: right, bottom_left: left })?;
    }
    Ok(part)
}

fn thicken(slider: &FrameworkElement, look: &Quick, changed: &mut Vec<Changed>) -> Result<()> {
    let Some(high) = shade::slider_high(look) else { return Ok(()) };
    for name in ["HorizontalTrackRect", "HorizontalDecreaseRect"] {
        let Some(bar) = xaml::find_named(slider, 12, name) else { continue };
        let properties =
            [FrameworkElement::HeightProperty()?, FrameworkElement::MarginProperty()?, Rectangle::RadiusXProperty()?, Rectangle::RadiusYProperty()?];
        for property in properties {
            changed.push(Changed::new(&bar, property)?);
        }
        // It sticks out above and below, so the rest stays where it is and the bar is still behind the middle of the knob.
        let out = -(high - bar.Height().ok().filter(|h| h.is_finite()).unwrap_or(4.0)).max(0.0) / 2.0;
        bar.SetHeight(high)?;
        bar.SetMargin(Thickness { left: 0.0, top: out, right: 0.0, bottom: out })?;
        let bar: Rectangle = bar.cast()?;
        bar.SetRadiusX(high / 2.0)?;
        bar.SetRadiusY(high / 2.0)?;
    }
    Ok(())
}

// ---- Colors ----

type Named = Vec<(String, Brush)>;

fn pack([r, g, b]: Rgb, alpha: f64) -> Color {
    Color { a: (alpha * 255.0) as u8, r: r as u8, g: g as u8, b: b as u8 }
}

fn plain(color: Rgb, alpha: f64) -> Result<Brush> {
    SolidColorBrush::CreateInstanceWithColor(pack(color, alpha))?.cast()
}

fn gradient(stops: &[(f64, Color)], from: Point, to: Point) -> Result<Brush> {
    let brush = LinearGradientBrush::new()?;
    brush.SetStartPoint(from)?;
    brush.SetEndPoint(to)?;
    let list = brush.cast::<IGradientBrush>()?.GradientStops()?;
    for &(offset, color) in stops {
        let stop = GradientStop::new()?;
        stop.SetOffset(offset)?;
        stop.SetColor(color)?;
        list.cast::<IVector<GradientStop>>()?.Append(&stop)?;
    }
    brush.cast()
}

const WHITE: Rgb = [255.0; 3];
const BLACK: Rgb = [0.0; 3];
/// How Windows ends the names: normal, under the mouse, and pressed
const STATES: [&str; 3] = ["", "PointerOver", "Pressed"];

fn button_colors(look: &Quick, is_light: bool, part: Part) -> Result<Named> {
    let mut named = Vec::new();
    for family in ["ToggleButton", "SplitToggle"] {
        if let Some(colors) = shade::tile_colors(look) {
            // The two halves share one gradient.
            let (from, to) = match part {
                Part::Whole => (Point { x: 0.0, y: 0.0 }, Point { x: 1.0, y: 1.0 }),
                Part::Left => (Point { x: 0.0, y: 0.0 }, Point { x: 2.0, y: 1.0 }),
                Part::Right => (Point { x: -1.0, y: 0.0 }, Point { x: 1.0, y: 1.0 }),
            };
            let words = if shade::needs_black(&colors) { [10.0, 12.0, 16.0] } else { WHITE };
            for (state, (toward, amount)) in STATES.into_iter().zip([(WHITE, 0.0), (WHITE, 0.16), (BLACK, 0.14)]) {
                let stops: Vec<_> = colors.iter().map(|&(at, color)| (at, pack(shade::mix(color, toward, amount), 1.0))).collect();
                named.push((format!("{family}BackgroundChecked{state}"), gradient(&stops, from, to)?));
                named.push((format!("{family}ForegroundChecked{state}"), plain(words, 1.0)?));
                named.push((format!("{family}BorderBrushChecked{state}"), plain(WHITE, 0.0)?));
            }
        }
        // On a light panel it's the other way around.
        let ink = if is_light { BLACK } else { WHITE };
        let (fills, line) = match look.off {
            off::GLASS => ([(0.2, 0.09), (0.28, 0.15), (0.12, 0.06)], 0.0),
            off::LINE => ([(0.0, 0.0), (0.1, 0.1), (0.05, 0.05)], 0.36),
            off::BARE => ([(0.0, 0.0), (0.1, 0.1), (0.05, 0.05)], 0.0),
            _ => continue,
        };
        for (state, (top, bottom)) in STATES.into_iter().zip(fills) {
            let stops = [(0.0, pack(ink, top)), (0.6, pack(ink, bottom)), (1.0, pack(ink, bottom))];
            named.push((format!("{family}Background{state}"), gradient(&stops, Point { x: 0.0, y: 0.0 }, Point { x: 0.0, y: 1.0 })?));
            named.push((format!("{family}BorderBrush{state}"), plain(ink, line)?));
        }
    }
    Ok(named)
}

fn slider_colors(look: &Quick, is_light: bool) -> Result<Named> {
    let mut named = Vec::new();
    let ink = if is_light { BLACK } else { WHITE };
    if shade::slider_high(look).is_some() {
        for state in STATES {
            named.push((format!("SliderTrackFill{state}"), plain(ink, 0.2)?));
        }
    }
    let Some(colors) = shade::tile_colors(look) else { return Ok(named) };
    let last = colors.last().map_or(WHITE, |(_, color)| *color);
    let stops: Vec<_> = colors.iter().map(|&(at, color)| (at, pack(color, 1.0))).collect();
    for state in STATES {
        named.push((format!("SliderTrackValueFill{state}"), gradient(&stops, Point { x: 0.0, y: 0.0 }, Point { x: 1.0, y: 0.0 })?));
        named.push((format!("SliderThumbBackground{state}"), plain(last, 1.0)?));
        named.push((format!("SliderOuterThumbBackground{state}"), plain(WHITE, 1.0)?));
    }
    Ok(named)
}
