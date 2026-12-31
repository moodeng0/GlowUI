//! Things that move on the taskbar while a song plays. Windows' own part for drawing the screen keeps them going, so
//! Explorer has nothing to do for it.

use crate::windows::*;
use windows_core::*;
use windows_numerics::Vector3;
use windows_time::TimeSpan;

/// One piece on the taskbar that can move.
pub struct Mover {
    visual: Visual,
    maker: Compositor,
}

fn time(seconds: f64) -> TimeSpan {
    TimeSpan { duration: (seconds * 1e7) as i64 }
}

impl Mover {
    pub fn new(element: &impl Interface) -> Result<Self> {
        let element: UIElement = element.cast()?;
        ElementCompositionPreview::SetIsTranslationEnabled(&element, true)?;
        let visual = ElementCompositionPreview::GetElementVisual(&element)?;
        let maker = visual.cast::<ICompositionObject>()?.Compositor()?;
        Ok(Self { visual, maker })
    }

    /// Growing and turning happens around this point.
    pub fn around(&self, x: f64, y: f64) -> Result<()> {
        self.visual.SetCenterPoint(Vector3 { x: x as f32, y: y as f32, z: 0.0 })
    }

    pub fn grow(&self, x: f64, y: f64) -> Result<()> {
        self.stop("Scale.X")?;
        self.stop("Scale.Y")?;
        self.visual.SetScale(Vector3 { x: x as f32, y: y as f32, z: 1.0 })
    }

    pub fn see(&self, opacity: f64) -> Result<()> {
        self.stop("Opacity")?;
        self.visual.SetOpacity(opacity as f32)
    }

    pub fn stop(&self, what: &str) -> Result<()> {
        self.visual.cast::<ICompositionObject>()?.StopAnimation(what)
    }

    fn start(&self, what: &str, steps: &ScalarKeyFrameAnimation) -> Result<()> {
        self.visual.cast::<ICompositionObject>()?.StartAnimation(what, &steps.cast::<CompositionAnimation>()?)
    }

    fn steps(&self, steps: &[(f64, f64)], seconds: f64, is_even: bool) -> Result<ScalarKeyFrameAnimation> {
        let all = self.maker.CreateScalarKeyFrameAnimation()?;
        let even = self.maker.CreateLinearEasingFunction()?.cast::<CompositionEasingFunction>()?;
        for &(at, value) in steps {
            if is_even {
                all.InsertKeyFrameWithEasingFunction(at as f32, value as f32, &even)?;
            } else {
                all.InsertKeyFrame(at as f32, value as f32)?;
            }
        }
        all.cast::<IKeyFrameAnimation>()?.SetDuration(time(seconds))?;
        Ok(all)
    }

    /// Goes through these steps again and again. The first number of each is when, from 0 to 1.
    pub fn repeat(&self, what: &str, steps: &[(f64, f64)], seconds: f64, wait: f64) -> Result<()> {
        let all = self.steps(steps, seconds, false)?;
        let more: IKeyFrameAnimation = all.cast()?;
        more.SetDelayTime(time(wait))?;
        more.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        self.start(what, &all)
    }

    /// The same at an even speed.
    pub fn repeat_evenly(&self, what: &str, steps: &[(f64, f64)], seconds: f64) -> Result<()> {
        let all = self.steps(steps, seconds, true)?;
        all.cast::<IKeyFrameAnimation>()?.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        self.start(what, &all)
    }

    pub fn once(&self, what: &str, steps: &[(f64, f64)], seconds: f64, is_even: bool) -> Result<()> {
        self.start(what, &self.steps(steps, seconds, is_even)?)
    }

    /// Hides the right side of it, and shows it bit by bit until all of it is there. `from` is how much there is
    /// already, from 0 to 1. Without a time it stays that way.
    pub fn fill(&self, width: f64, from: f64, seconds: Option<f64>) -> Result<()> {
        let clip = self.maker.CreateInsetClip()?;
        let left = (width * (1.0 - from)).max(0.0);
        clip.SetRightInset(left as f32)?;
        self.visual.SetClip(&clip.cast::<CompositionClip>()?)?;
        if let Some(seconds) = seconds {
            let steps = self.steps(&[(0.0, left), (1.0, 0.0)], seconds, true)?;
            clip.cast::<ICompositionObject>()?.StartAnimation("RightInset", &steps.cast::<CompositionAnimation>()?)?;
        }
        Ok(())
    }

    /// Turns around and around, starting from where it is now.
    pub fn spin(&self, seconds: f64) -> Result<()> {
        let all = self.maker.CreateScalarKeyFrameAnimation()?;
        let even = self.maker.CreateLinearEasingFunction()?.cast::<CompositionEasingFunction>()?;
        let steps: IKeyFrameAnimation = all.cast()?;
        steps.InsertExpressionKeyFrameWithEasingFunction(0.0, "this.StartingValue", &even)?;
        steps.InsertExpressionKeyFrameWithEasingFunction(1.0, "this.StartingValue + 360", &even)?;
        steps.SetDuration(time(seconds))?;
        steps.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        self.start("RotationAngleInDegrees", &all)
    }
}

/// Soft light around some words, on a piece behind them.
pub struct Light {
    sprite: SpriteVisual,
    shadow: DropShadow,
}

impl Light {
    pub fn new(behind: &impl Interface, blur: f64) -> Result<Self> {
        let element: UIElement = behind.cast()?;
        let maker = ElementCompositionPreview::GetElementVisual(&element)?.cast::<ICompositionObject>()?.Compositor()?;
        let (sprite, shadow) = (maker.CreateSpriteVisual()?, maker.cast::<ICompositor2>()?.CreateDropShadow()?);
        shadow.SetBlurRadius(blur as f32)?;
        sprite.cast::<ISpriteVisual2>()?.SetShadow(&shadow.cast::<CompositionShadow>()?)?;
        ElementCompositionPreview::SetElementChildVisual(&element, &sprite.cast::<Visual>()?)?;
        Ok(Self { sprite, shadow })
    }

    /// Call this again when the words are different.
    pub fn follow(&self, words: &TextBlock, color: Color) -> Result<()> {
        let size: IFrameworkElement = words.cast()?;
        let size = windows_numerics::Vector2 { x: size.ActualWidth()? as f32, y: size.ActualHeight()? as f32 };
        self.shadow.SetColor(color)?;
        self.shadow.SetMask(&words.cast::<ITextBlock4>()?.GetAlphaMask()?)?;
        self.sprite.cast::<IVisual>()?.SetSize(size)
    }
}
