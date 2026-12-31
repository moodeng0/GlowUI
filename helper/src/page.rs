//! Glass behind a whole window that's made of the same parts as the pop-ups: the Settings app.

use crate::{glass, notes::{Popup, style}, popup, windows::*, xaml::Changed};
use std::cell::RefCell;
use windows_collections::IVector;
use windows_core::*;
use windows_numerics::Vector2;

/// Everything in Settings is on this.
pub const SETTINGS: &str = "RootPageGrid";

struct Glassed {
    page: Weak<FrameworkElement>,
    look: Popup,
    is_light: bool,
    before: Changed,
}

thread_local! {
    static GLASSED: RefCell<Vec<Glassed>> = const { RefCell::new(Vec::new()) };
}

pub fn draw(page: &FrameworkElement, look: Popup) -> Result<()> {
    let ours = GLASSED.with_borrow_mut(|all| {
        all.retain(|g| g.page.upgrade().is_some());
        let at = all.iter().position(|g| g.page.upgrade().as_ref() == Some(page))?;
        Some(all.swap_remove(at))
    });
    if look.style == style::NORMAL {
        let Some(ours) = ours else { return Ok(()) };
        popup::put_light(page, None)?;
        return ours.before.undo();
    }
    let is_light = page.cast::<IFrameworkElement6>()?.ActualTheme()? == ElementTheme::Light;
    let is_same = ours.as_ref().is_some_and(|ours| ours.look == look && ours.is_light == is_light);
    let before = match ours {
        Some(ours) => ours.before,
        None => Changed::new(page, Panel::BackgroundProperty()?)?,
    };
    let ours = Glassed { page: page.downgrade()?, look, is_light, before };
    GLASSED.with_borrow_mut(|all| all.push(ours));
    if is_same {
        return Ok(());
    }

    let all = Grid::new()?;
    let element: FrameworkElement = all.cast()?;
    element.cast::<IFrameworkElement>()?.SetName(popup::NAME)?;
    all.cast::<IUIElement>()?.SetIsHitTestVisible(false)?;
    // The page has rows. This goes behind all of them.
    Grid::SetRowSpan(&element, 99)?;
    Grid::SetColumnSpan(&element, 99)?;
    let layers: IVector<UIElement> = all.cast::<IPanel>()?.Children()?.cast()?;
    if look.style != style::SOLID {
        layers.Append(&blur()?)?;
        // Black words need something light behind them. In the dark, "Deep" gets a bit darker.
        let calm = if is_light { glass::color(0xFFFFFFFF, 0.55) } else { glass::color(0xFF000000, look.cover.clamp(0, 100) as f64 / 100.0) };
        layers.Append(&fill(calm)?)?;
    }
    layers.Append(&fill(glass::color(look.color, 1.0))?)?;
    popup::put_light(page, Some(element.cast()?))
}

fn fill(color: Color) -> Result<UIElement> {
    let layer = Rectangle::new()?;
    layer.cast::<IShape>()?.SetFill(&SolidColorBrush::CreateInstanceWithColor(color)?)?;
    layer.cast()
}

/// Windows' own acrylic goes flat as soon as another window is in front. What that's made of doesn't.
fn blur() -> Result<UIElement> {
    let under: UIElement = Grid::new()?.cast()?;
    let compositor = ElementCompositionPreview::GetElementVisual(&under)?.cast::<ICompositionObject>()?.Compositor()?;
    let sprite = compositor.CreateSpriteVisual()?;
    sprite.SetBrush(&compositor.cast::<ICompositor3>()?.CreateHostBackdropBrush()?.cast::<CompositionBrush>()?)?;
    sprite.cast::<IVisual2>()?.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
    ElementCompositionPreview::SetElementChildVisual(&under, &sprite.cast::<Visual>()?)?;
    Ok(under)
}
