//! Makes the dark backgrounds in Explorer's windows see-through.
//!
//! The old parts of Windows paint without knowing about see-through. They leave zeros in the part of every pixel that
//! says how see-through it is, and on a window that's glass all over, Windows shows black pixels with a zero as nothing
//! but glass. So all that's needed is to paint black where Explorer wants to paint its dark gray. White letters stay
//! white. This can't work with a light theme, because black letters would disappear.

use super::{dark, tasks, glass::{Paints, is_glass_thread, paints}, imports::{self, Swap}};
use crate::{log, notes::extra, windows::*};
use core::ffi::c_void;
use std::sync::{
    LazyLock,
    atomic::{AtomicBool, AtomicPtr, Ordering::Relaxed},
};
use windows_core::*;

/// The modules that paint what's in a folder window or a dialog
const MODULES: [&str; 10] = ["dui70.dll", "duser.dll", "comctl32.dll", "explorerframe.dll", "shell32.dll", "windows.storage.dll", "comdlg32.dll", "explorer.exe", "taskmgr.exe", "chartv.dll"];

type FillRectFn = unsafe extern "system" fn(HDC, *const RECT, HBRUSH) -> i32;
type ExtTextOutFn = unsafe extern "system" fn(HDC, i32, i32, u32, *const RECT, PCWSTR, u32, *const i32) -> BOOL;
type TextOutFn = unsafe extern "system" fn(HDC, i32, i32, PCWSTR, i32) -> BOOL;
type DrawTextFn = unsafe extern "system" fn(HDC, PWSTR, i32, *mut RECT, u32) -> i32;
type DrawTextExFn = unsafe extern "system" fn(HDC, PWSTR, i32, *mut RECT, u32, *const c_void) -> i32;
type PatBltFn = unsafe extern "system" fn(HDC, i32, i32, i32, i32, u32) -> BOOL;
type StretchFn = unsafe extern "system" fn(HDC, i32, i32, i32, i32, HDC, i32, i32, i32, i32, u32) -> BOOL;
type BlendFn = unsafe extern "system" fn(HDC, *const RECT, HBRUSH, u8, i32, i32) -> BOOL;
type ParentFn = unsafe extern "system" fn(HWND, HDC, *const RECT) -> HRESULT;
type ParentExFn = unsafe extern "system" fn(HWND, HDC, u32, *const RECT) -> HRESULT;
type ThemeTextFn = unsafe extern "system" fn(HTHEME, HDC, i32, i32, PCWSTR, i32, u32, *mut RECT, *const TextOptions) -> HRESULT;
type SetAlphaFn = unsafe extern "system" fn(isize, *const RECT, u8) -> HRESULT;
type AlphaBlendFn = unsafe extern "system" fn(HDC, i32, i32, i32, i32, HDC, i32, i32, i32, i32, u32) -> BOOL;
type FrameFn = unsafe extern "system" fn(HWND, *const MARGINS) -> HRESULT;
type AttributeFn = unsafe extern "system" fn(HWND, u32, *const c_void, u32) -> HRESULT;
type ThemeFn = unsafe extern "system" fn(HTHEME, HDC, i32, i32, *const RECT, *const RECT) -> HRESULT;
type ThemeExFn = unsafe extern "system" fn(HTHEME, HDC, i32, i32, *const RECT, *const c_void) -> HRESULT;

static FILL_RECT: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
static EXT_TEXT_OUT: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
static TEXT_OUT: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
static DRAW_TEXT: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
static DRAW_TEXT_EX: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
static PAT_BLT: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
static STRETCH: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
static BLEND: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
static PARENT: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
static PARENT_EX: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
static THEME_TEXT: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
static SET_ALPHA: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
static ALPHA_BLEND: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
static FRAME: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
static ATTRIBUTE: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
static THEME: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
static THEME_EX: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());

pub fn start() {
    if *super::IS_TASK_MANAGER {
        // This part of Windows wants a frame of its own every time the window gets another size.
        imports::swap(&["uxtheme.dll"], &[Swap { library: w!("dwmapi.dll"), name: c"DwmExtendFrameIntoClientArea", number: None, ours: frame as _, real: &FRAME }]);
    }
    imports::swap(
        &MODULES,
        &[
            Swap { library: w!("user32.dll"), name: c"FillRect", number: None, ours: fill_rect as _, real: &FILL_RECT },
            Swap { library: w!("gdi32.dll"), name: c"ExtTextOutW", number: None, ours: ext_text_out as _, real: &EXT_TEXT_OUT },
            Swap { library: w!("gdi32.dll"), name: c"TextOutW", number: None, ours: text_out as _, real: &TEXT_OUT },
            Swap { library: w!("user32.dll"), name: c"DrawTextW", number: None, ours: draw_text as _, real: &DRAW_TEXT },
            Swap { library: w!("user32.dll"), name: c"DrawTextExW", number: None, ours: draw_text_ex as _, real: &DRAW_TEXT_EX },
            Swap { library: w!("gdi32.dll"), name: c"PatBlt", number: None, ours: pat_blt as _, real: &PAT_BLT },
            Swap { library: w!("gdi32.dll"), name: c"StretchBlt", number: None, ours: stretch as _, real: &STRETCH },
            Swap { library: w!("gdi32.dll"), name: c"GdiAlphaBlend", number: None, ours: alpha_blend as _, real: &ALPHA_BLEND },
            Swap { library: w!("duser.dll"), name: c"UtilDrawBlendRect", number: None, ours: blend as _, real: &BLEND },
            Swap { library: w!("uxtheme.dll"), name: c"DrawThemeParentBackground", number: None, ours: parent as _, real: &PARENT },
            Swap { library: w!("uxtheme.dll"), name: c"DrawThemeParentBackgroundEx", number: None, ours: parent_ex as _, real: &PARENT_EX },
            Swap { library: w!("uxtheme.dll"), name: c"DrawThemeTextEx", number: None, ours: theme_text as _, real: &THEME_TEXT },
            Swap { library: w!("user32.dll"), name: c"SetLayeredWindowAttributes", number: None, ours: tasks::set_layered as _, real: &tasks::SET_LAYERED },
            Swap { library: w!("dwmapi.dll"), name: c"DwmExtendFrameIntoClientArea", number: None, ours: frame as _, real: &FRAME },
            Swap { library: w!("dwmapi.dll"), name: c"DwmSetWindowAttribute", number: None, ours: attribute as _, real: &ATTRIBUTE },
            Swap { library: w!("uxtheme.dll"), name: c"BufferedPaintSetAlpha", number: None, ours: set_alpha as _, real: &SET_ALPHA },
            Swap { library: w!("uxtheme.dll"), name: c"DrawThemeBackground", number: None, ours: theme as _, real: &THEME },
            Swap { library: w!("uxtheme.dll"), name: c"DrawThemeBackgroundEx", number: Some(47), ours: theme_ex as _, real: &THEME_EX },
        ],
    );
}

pub fn stop() {
    imports::undo();
}

static ROUND_BARS: AtomicBool = AtomicBool::new(false);

/// Round corners for the bars of disks. Returns true if that's different now.
pub fn round_bars(on: bool) -> bool {
    ROUND_BARS.swap(on, Relaxed) != on
}

/// A bar that shows how full a disk is: first the empty one, and then the full part on top of it.
unsafe fn paint_bar(theme: HTHEME, dc: HDC, part: i32, state: i32, area: *const RECT, clip: *const RECT) -> Option<()> {
    const FULL: i32 = 5;
    const EMPTY: i32 = 11;
    const OVER_WITH_ALPHA: u32 = 0x01FF0000;
    unsafe {
        let area = area.as_ref()?;
        let (w, h) = (area.right - area.left, area.bottom - area.top);
        if !ROUND_BARS.load(Relaxed) || !matches!(part, FULL | EMPTY) || w <= 0 || h <= 0 || !class_of(theme).ends_with("Progress") {
            return None;
        }
        // Windows knows the color: blue, or red if the disk is almost full.
        let color = if part == FULL {
            on_the_side(dc, w, h, |side, pixels| {
                let real: ThemeFn = core::mem::transmute(THEME.load(Relaxed));
                let _ = real(theme, side, part, state, &RECT { left: 0, top: 0, right: w, bottom: h }, core::ptr::null());
                let _ = GdiFlush();
                pixels[(h / 2 * w + w / 2) as usize]
            })?
        } else if super::glass::is_dark() {
            [255; 4]
        } else {
            [0; 4]
        };
        // A little slimmer than Windows draws them, and as round as they can be.
        let edge = (h as f32 * 0.14).round();
        let (high, round) = (h as f32 - 2.0 * edge, (h as f32 / 2.0 - edge).min(w as f32 / 2.0));
        on_the_side(dc, w, h, |side, pixels| {
            for (i, pixel) in pixels.iter_mut().enumerate() {
                let (x, y) = ((i as i32 % w) as f32 + 0.5, (i as i32 / w) as f32 + 0.5 - edge);
                let far = |at: f32, size: f32| (round - at.min(size - at)).max(0.0);
                let inside = if y < 0.0 || y > high { 0.0 } else { (round + 0.5 - far(x, w as f32).hypot(far(y, high))).clamp(0.0, 1.0) };
                let strength = if part == FULL { inside } else { 0.17 * inside };
                // The full part gets lighter toward its end.
                let light = if part == FULL { 0.28 * x / w as f32 } else { 0.0 };
                for (to, from) in pixel.iter_mut().zip(color) {
                    *to = ((from as f32 + (255.0 - from as f32) * light) * strength).round() as u8;
                }
                pixel[3] = (255.0 * strength).round() as u8;
            }
            let mut to = *area;
            if let Some(clip) = clip.as_ref() {
                to = RECT { left: to.left.max(clip.left), top: to.top.max(clip.top), right: to.right.min(clip.right), bottom: to.bottom.min(clip.bottom) };
            }
            let (wide, tall) = (to.right - to.left, to.bottom - to.top);
            if wide > 0 && tall > 0 {
                let real: AlphaBlendFn = core::mem::transmute(ALPHA_BLEND.load(Relaxed));
                let _ = real(dc, to.left, to.top, wide, tall, side, to.left - area.left, to.top - area.top, wide, tall, OVER_WITH_ALPHA);
            }
        })
    }
}

/// The dark grays of Windows' own dark theme. A color someone picked is almost never this dark and this gray.
fn is_background(color: u32) -> bool {
    let [r, g, b, _] = color.to_le_bytes();
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    (1..=0x2C).contains(&most) && most - least <= 4
}

/// The same color, but light enough to read on something dark.
pub fn lighten(color: u32) -> u32 {
    let [r, g, b, _] = color.to_le_bytes().map(|c| c as f32 / 255.0);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let light = (most + least) / 2.0;
    let wanted = 0.78 - light * 0.2;
    if light >= 0.66 {
        return color;
    }
    let part = |c: f32| {
        // Moves every part toward white by the same share, so blue stays blue.
        let new = if light >= 1.0 { 1.0 } else { c + (1.0 - c) * (wanted - light) / (1.0 - light) };
        (new.clamp(0.0, 1.0) * 255.0) as u8
    };
    u32::from_le_bytes([part(r), part(g), part(b), 0])
}

pub fn black_brush() -> HBRUSH {
    const BLACK: i32 = 4;
    unsafe { GetStockObject(BLACK) as HBRUSH }
}

/// The thin lines between the parts of a dialog
pub fn line_brush() -> HBRUSH {
    static BRUSH: LazyLock<usize> = LazyLock::new(|| unsafe { CreateSolidBrush(0x505050) as usize });
    *BRUSH as HBRUSH
}

/// The backgrounds of windows that are light
fn is_light_background(color: u32) -> bool {
    matches!(color & 0xFFFFFF, 0xFFFFFF | 0xF0F0F0 | 0xF9F9F9 | 0xFBFBFB | 0xFDFDFD | 0xF3F3F3)
}

/// True if it's a brush for a background that should be glass.
unsafe fn is_for_background(brush: HBRUSH, paints: Paints) -> bool {
    const PLAIN: u32 = 0;
    let light = paints == Paints::GlassOnLight;
    // Very low numbers aren't brushes, but names of colors.
    if (brush as usize) < 64 {
        const WINDOW: usize = 6;
        const DIALOG: usize = 16;
        return light && matches!(brush as usize, WINDOW | DIALOG);
    }
    let mut kind = LOGBRUSH::default(); // "the color of the paper" also comes out right here
    let is_known = unsafe { GetObjectW(brush as _, size_of::<LOGBRUSH>() as i32, &mut kind as *mut _ as _) } > 0;
    is_known && kind.lbStyle == PLAIN && (is_background(kind.lbColor) || light && is_light_background(kind.lbColor))
}

unsafe extern "system" fn fill_rect(dc: HDC, area: *const RECT, brush: HBRUSH) -> i32 {
    unsafe {
        let real: FillRectFn = core::mem::transmute(FILL_RECT.load(Relaxed));
        let paints = paints();
        let is_ours = paints != Paints::Other && is_for_background(brush, paints);
        real(dc, area, if is_ours { black_brush() } else { brush })
    }
}

/// Dark letters are hard to read on glass, and black ones aren't there at all. So they get a lighter color, but only
/// while they're painted: Windows also uses the text color to cut out icons, and those would turn black.
unsafe fn in_light<T>(dc: HDC, paint: impl FnOnce() -> T) -> T {
    unsafe {
        let color = GetTextColor(dc);
        // With a 1 in the highest part it's not a color but a number in a list.
        if color >> 24 == 1 || lighten(color) == color || paints() != Paints::GlassOnLight {
            return paint();
        }
        SetTextColor(dc, lighten(color));
        let done = paint();
        SetTextColor(dc, color);
        done
    }
}

unsafe extern "system" fn text_out(dc: HDC, x: i32, y: i32, text: PCWSTR, count: i32) -> BOOL {
    unsafe {
        let real: TextOutFn = core::mem::transmute(TEXT_OUT.load(Relaxed));
        in_light(dc, || real(dc, x, y, text, count))
    }
}

unsafe extern "system" fn draw_text(dc: HDC, text: PWSTR, count: i32, area: *mut RECT, how: u32) -> i32 {
    unsafe {
        let real: DrawTextFn = core::mem::transmute(DRAW_TEXT.load(Relaxed));
        in_light(dc, || real(dc, text, count, area, how))
    }
}

unsafe extern "system" fn draw_text_ex(dc: HDC, text: PWSTR, count: i32, area: *mut RECT, how: u32, more: *const c_void) -> i32 {
    unsafe {
        let real: DrawTextExFn = core::mem::transmute(DRAW_TEXT_EX.load(Relaxed));
        in_light(dc, || real(dc, text, count, area, how, more))
    }
}

unsafe extern "system" fn pat_blt(dc: HDC, x: i32, y: i32, w: i32, h: i32, how: u32) -> BOOL {
    const COPY: u32 = 0x00F00021;
    const BLACK: u32 = 0x00000042;
    const BRUSH: u32 = 2;
    unsafe {
        let real: PatBltFn = core::mem::transmute(PAT_BLT.load(Relaxed));
        let paints = paints();
        let is_ours = how == COPY && paints != Paints::Other && is_for_background(GetCurrentObject(dc, BRUSH) as HBRUSH, paints);
        real(dc, x, y, w, h, if is_ours { BLACK } else { how })
    }
}

/// The top of the Control Panel is a tiny white picture, stretched as wide as the window.
#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn stretch(dc: HDC, x: i32, y: i32, w: i32, h: i32, from: HDC, fx: i32, fy: i32, fw: i32, fh: i32, how: u32) -> BOOL {
    unsafe {
        let real: StretchFn = core::mem::transmute(STRETCH.load(Relaxed));
        if paints() == Paints::GlassOnLight && w > fw && [(0, 0), (fw / 2, fh / 2), (fw - 1, fh - 1)].iter().all(|&(px, py)| is_light_background(GetPixel(from, fx + px, fy + py))) {
            let fill: FillRectFn = core::mem::transmute(FILL_RECT.load(Relaxed));
            return BOOL(fill(dc, &RECT { left: x, top: y, right: x + w, bottom: y + h }, black_brush()));
        }
        real(dc, x, y, w, h, from, fx, fy, fw, fh, how)
    }
}

/// Something light mixed over a background that's gone now
unsafe extern "system" fn blend(dc: HDC, area: *const RECT, brush: HBRUSH, strength: u8, w: i32, h: i32) -> BOOL {
    unsafe {
        let real: BlendFn = core::mem::transmute(BLEND.load(Relaxed));
        let paints = paints();
        if paints == Paints::GlassOnLight && is_for_background(brush, paints) { true.into() } else { real(dc, area, brush, strength, w, h) }
    }
}

/// Black signs are hard to see on dark glass, so they turn white. Pictures with colors stay the way they are.
#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn alpha_blend(dc: HDC, x: i32, y: i32, w: i32, h: i32, from: HDC, fx: i32, fy: i32, fw: i32, fh: i32, how: u32) -> BOOL {
    const BIGGEST: i32 = 40;
    const USES_ALPHA: u32 = 1;
    const COPY: u32 = 0x00CC0020;
    unsafe {
        let real: AlphaBlendFn = core::mem::transmute(ALPHA_BLEND.load(Relaxed));
        if paints() == Paints::GlassOnLight && how >> 24 == USES_ALPHA && (1..=BIGGEST).contains(&fw) && (1..=BIGGEST).contains(&fh) {
            let mut done = false.into();
            let is_ours = on_the_side(dc, fw, fh, |side, pixels| {
                let _ = BitBlt(side, 0, 0, fw, fh, from, fx, fy, COPY);
                let _ = GdiFlush();
                if is_dark_sign(pixels) {
                    pixels.iter_mut().for_each(|pixel| *pixel = [pixel[3]; 4]);
                    done = real(dc, x, y, w, h, side, 0, 0, fw, fh, how);
                    return true;
                }
                false
            });
            if is_ours == Some(true) {
                return done;
            }
        }
        real(dc, x, y, w, h, from, fx, fy, fw, fh, how)
    }
}

/// True for a picture that has nothing but dark gray and black in it.
fn is_dark_sign(pixels: &[[u8; 4]]) -> bool {
    let mut seen = 0;
    for &[b, g, r, alpha] in pixels.iter().filter(|p| p[3] > 40) {
        let (most, least) = (r.max(g).max(b) as u32, r.min(g).min(b) as u32);
        // The colors have the alpha in them already.
        if most * 255 / alpha as u32 > 110 || most - least > 16 {
            return false;
        }
        seen += 1;
    }
    seen > 0 && seen < pixels.len()
}

/// A control with see-through corners asks what's behind it. That's always glass.
unsafe fn paint_parent(window: HWND, dc: HDC, area: *const RECT) -> bool {
    unsafe {
        if paints() != Paints::GlassOnLight || dark::is_folder(window) {
            return false; // the top of the Control Panel is dark and has a background of its own
        }
        let mut all = RECT::default();
        let _ = GetClientRect(window, &mut all);
        let real: FillRectFn = core::mem::transmute(FILL_RECT.load(Relaxed));
        real(dc, if area.is_null() { &all } else { area }, black_brush());
        true
    }
}

unsafe extern "system" fn parent(window: HWND, dc: HDC, area: *const RECT) -> HRESULT {
    unsafe {
        let real: ParentFn = core::mem::transmute(PARENT.load(Relaxed));
        if paint_parent(window, dc, area) { HRESULT(0) } else { real(window, dc, area) }
    }
}

unsafe extern "system" fn parent_ex(window: HWND, dc: HDC, how: u32, area: *const RECT) -> HRESULT {
    unsafe {
        let real: ParentExFn = core::mem::transmute(PARENT_EX.load(Relaxed));
        if paint_parent(window, dc, area) { HRESULT(0) } else { real(window, dc, how, area) }
    }
}

/// Explorer sets up its own frame again whenever it likes, such as while a new window opens. With glass on, that would
/// turn the top of the window black.
unsafe extern "system" fn frame(window: HWND, margins: *const MARGINS) -> HRESULT {
    unsafe {
        let real: FrameFn = core::mem::transmute(FRAME.load(Relaxed));
        log!("frame of {} by {} {}", super::class(window), (*margins).cyTopHeight, super::glass::has(window));
        if super::glass::has(window) { HRESULT(0) } else { real(window, margins) }
    }
}

unsafe extern "system" fn attribute(window: HWND, which: u32, value: *const c_void, size: u32) -> HRESULT {
    unsafe {
        let real: AttributeFn = core::mem::transmute(ATTRIBUTE.load(Relaxed));
        if !super::glass::has(window) {
            let done = real(window, which, value, size);
            if which == super::glass::DARK_TITLE && *super::IS_TASK_MANAGER {
                super::look_again(); // it may be dark from now on
            }
            return done;
        }
        if super::glass::OURS.contains(&which) {
            return HRESULT(0);
        }
        let done = real(window, which, value, size);
        if which == super::glass::DARK_TITLE && *super::IS_TASK_MANAGER {
            // It sets this again before some of its pages, and Windows forgets the rest then.
            super::glass::dress(window, &super::look());
            super::look_again(); // or it's light now
        }
        done
    }
}

/// The field for searching in the Control Panel says that nothing shows through it.
unsafe extern "system" fn set_alpha(buffer: isize, area: *const RECT, alpha: u8) -> HRESULT {
    unsafe {
        let real: SetAlphaFn = core::mem::transmute(SET_ALPHA.load(Relaxed));
        let is_ours = paints() == Paints::GlassOnLight && super::look().has(extra::TOP_BAR);
        real(buffer, area, if is_ours { 0 } else { alpha })
    }
}

/// How `DrawThemeTextEx` wants to hear about a color
#[repr(C)]
#[derive(Clone, Copy)]
struct TextOptions {
    size: u32,
    uses: u32,
    text: u32,
    rest: [usize; 7],
}

unsafe extern "system" fn theme_text(theme: HTHEME, dc: HDC, part: i32, state: i32, text: PCWSTR, count: i32, how: u32, area: *mut RECT, options: *const TextOptions) -> HRESULT {
    const HAS_COLOR: u32 = 1;
    const TEXT_COLOR: i32 = 3803;
    unsafe {
        let real: ThemeTextFn = core::mem::transmute(THEME_TEXT.load(Relaxed));
        if paints() != Paints::GlassOnLight || !options.is_null() && (*options).size as usize != size_of::<TextOptions>() {
            return real(theme, dc, part, state, text, count, how, area, options);
        }
        let mut mine = if options.is_null() { TextOptions { size: size_of::<TextOptions>() as u32, uses: 0, text: 0, rest: [0; 7] } } else { *options };
        if mine.uses & HAS_COLOR == 0 {
            mine.text = GetTextColor(dc);
            let _ = GetThemeColor(theme, part, state, TEXT_COLOR, &mut mine.text);
            mine.uses |= HAS_COLOR;
        }
        mine.text = lighten(mine.text);
        real(theme, dc, part, state, text, count, how, area, &mine)
    }
}

unsafe extern "system" fn ext_text_out(dc: HDC, x: i32, y: i32, options: u32, area: *const RECT, text: PCWSTR, count: u32, gaps: *const i32) -> BOOL {
    const FILLS_BACKGROUND: u32 = 2;
    unsafe {
        let real: ExtTextOutFn = core::mem::transmute(EXT_TEXT_OUT.load(Relaxed));
        let color = GetBkColor(dc);
        if options & FILLS_BACKGROUND != 0 && (is_background(color) || is_light_background(color) && paints() == Paints::GlassOnLight) && is_glass_thread() {
            let before = SetBkColor(dc, 0);
            let done = in_light(dc, || real(dc, x, y, options, area, text, count, gaps));
            SetBkColor(dc, before);
            return done;
        }
        in_light(dc, || real(dc, x, y, options, area, text, count, gaps))
    }
}

/// What a theme is for, such as "Header".
fn class_of(theme: HTHEME) -> String {
    type GetClass = unsafe extern "system" fn(HTHEME, PWSTR, i32) -> HRESULT;
    static GET_CLASS: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
    const NUMBER: usize = 74;
    unsafe {
        if GET_CLASS.load(Relaxed).is_null() {
            let Some(found) = GetProcAddress(GetModuleHandleW(w!("uxtheme.dll")), PCSTR(NUMBER as _)) else { return String::new() };
            GET_CLASS.store(found as _, Relaxed);
        }
        let get: GetClass = core::mem::transmute(GET_CLASS.load(Relaxed));
        let mut name = [0u16; 128];
        if get(theme, PWSTR(name.as_mut_ptr()), name.len() as i32).is_err() {
            return String::new();
        }
        let end = name.iter().position(|&c| c == 0).unwrap_or(0);
        String::from_utf16_lossy(&name[..end])
    }
}

/// True for parts of a theme that are nothing but background.
fn is_empty_part(class: &str, part: i32, state: i32) -> bool {
    // A long name such as "DarkMode_ItemsView::Header" ends in what it's for.
    match class.rsplit("::").next().unwrap_or_default() {
        "Header" => matches!((part, state), (0, _) | (1 | 2 | 3, 0 | 1 | 4) | (5, 0 | 1)), // not while the mouse is on it
        "ScrollBar" => matches!(part, 4..=7 | 0 | 10 | 11),            // the track, and the corner
        "TreeView" | "ListView" | "ItemsView" => part == 0,
        "ControlPanel" => matches!(part, 1 | 2 | 12..=15), // the page, and what's next to it
        "PreviewPane" => part == 1, // the strip with what you picked
        "Tab" => matches!(part, 9 | 10 | 11),
        "TaskDialog" => matches!(part, 1 | 2 | 4 | 6..=11 | 15 | 16 | 18), // Run, and questions
        _ => false,
    }
}

/// Paints a part of a theme the way it looks on glass. False if it has to be painted the normal way.
unsafe fn paint_on_glass(theme: HTHEME, dc: HDC, part: i32, state: i32, area: *const RECT, clip: *const RECT) -> bool {
    unsafe {
        if area.is_null() || !is_glass_thread() {
            return false;
        }
        let class = class_of(theme);
        if class.ends_with("ControlPanel") {
            super::glass::found_light_page();
        }
        let is_empty = is_empty_part(&class, part, state);
        if crate::log::KEEP.load(Relaxed) {
            let r = &*area;
            log!("theme {class} {part} {state} at {},{} {}x{} {is_empty}", r.left, r.top, r.right - r.left, r.bottom - r.top);
        }
        if is_empty {
            let real: FillRectFn = core::mem::transmute(FILL_RECT.load(Relaxed));
            real(dc, area, black_brush());
            return true;
        }
        let is_light = paints() == Paints::GlassOnLight;
        match (class.rsplit("::").next().unwrap_or_default(), part) {
            // The strip with "Organize", its buttons and their little arrows
            ("CommandModule", 1) if is_light => paint_light(dc, &*area, clip, |_, _, _, _| 0.0).is_some(),
            ("CommandModule", 3..=5) if is_light => paint_light(dc, &*area, clip, |x, y, w, h| if state == 1 { 0.0 } else { 0.12 * corner(x, y, w, h, 4.0) }).is_some(),
            ("CommandModule", 6..=8) if is_light => paint_white(theme, dc, part, state, &*area, clip).is_some(),
            ("ScrollBar", _) => paint_without_background(theme, dc, part, state, &*area, clip).is_some(),
            // A row of the folder tree or of the files
            ("TreeView" | "ListView", 1) => {
                let strength = match state {
                    2 => 0.09,     // the mouse is on it
                    3 => 0.16,     // picked
                    5 => 0.13,     // picked, but you're doing something else
                    6 => 0.2,      // both
                    _ => return false,
                };
                paint_light(dc, &*area, clip, |x, y, w, h| strength * corner(x, y, w, h, 4.0)).is_some()
            }
            // The line between the tree and the files
            ("PreviewPane", 3) => paint_light(dc, &*area, clip, |x, _, w, _| if x as i32 == w / 2 { 0.14 } else { 0.0 }).is_some(),
            // The line above the buttons of a question
            ("TaskDialog", 17) => paint_light(dc, &*area, clip, |_, _, _, _| 0.12).is_some(),
            // The top of the Control Panel: its background, and the boxes for the address and for searching
            ("Rebar", 3 | 6) if super::look().has(extra::TOP_BAR) => paint_light(dc, &*area, clip, |_, _, _, _| 0.0).is_some(),
            ("AddressBand" | "SearchBox", 1) if super::look().has(extra::TOP_BAR) => paint_light(dc, &*area, clip, |x, y, w, h| {
                // Only a thin line around it
                0.26 * (corner(x, y, w, h, 4.0) - corner(x - 1.0, y - 1.0, w - 2, h - 2, 3.0))
            }).is_some(),
            _ => false,
        }
    }
}

/// How much of a pixel is inside a rectangle with round corners
fn corner(x: f32, y: f32, w: i32, h: i32, round: f32) -> f32 {
    let far = |at: f32, size: i32| (round - at.min(size as f32 - at)).max(0.0);
    (round + 0.5 - far(x, w).hypot(far(y, h))).clamp(0.0, 1.0)
}

/// Mixes some white over the glass. The size of the area comes after the middle of the pixel.
unsafe fn paint_light(dc: HDC, area: &RECT, clip: *const RECT, strength: impl Fn(f32, f32, i32, i32) -> f32) -> Option<()> {
    unsafe {
        paint_picture(dc, area, clip, |_, w, h, pixels| {
            for (i, pixel) in pixels.iter_mut().enumerate() {
                let (x, y) = (i as i32 % w, i as i32 / w);
                *pixel = [(strength(x as f32 + 0.5, y as f32 + 0.5, w, h) * 255.0).round() as u8; 4];
            }
            true
        })
    }
}

/// The handle and the arrows of a scroll bar are pictures with a dark background. This paints them on the side,
/// takes that background out, and copies the rest.
unsafe fn paint_without_background(theme: HTHEME, dc: HDC, part: i32, state: i32, area: &RECT, clip: *const RECT) -> Option<()> {
    unsafe {
        paint_picture(dc, area, clip, |side, w, h, pixels| {
            let real: ThemeFn = core::mem::transmute(THEME.load(Relaxed));
            if real(theme, side, part, state, &RECT { left: 0, top: 0, right: w, bottom: h }, core::ptr::null()).is_err() {
                return false;
            }
            let _ = GdiFlush();
            let back = pixels[0]; // the corner is always background
            if back[..3].iter().all(|&c| c > 0xE0) && back[3] == 255 || is_light_background(u32::from_le_bytes([back[2], back[1], back[0], 0])) {
                // Dark on light, so what's darker than the background becomes white.
                for pixel in pixels {
                    let darkest = pixel.iter().zip(back).take(3).map(|(&c, back)| back.saturating_sub(c)).max().unwrap_or(0) as u32;
                    *pixel = [(darkest * 340 / back[1] as u32).min(235) as u8; 4];
                }
                return true;
            }
            // Some parts have none, and only go on top of another one.
            if !is_background(u32::from_le_bytes([back[0], back[1], back[2], 0])) {
                return false;
            }
            for pixel in pixels {
                for (color, back) in pixel.iter_mut().zip(back) {
                    *color = (color.saturating_sub(back) as u32 * 255 / (255 - back.min(254) as u32)) as u8;
                }
                pixel[3] = 0;
            }
            true
        })
    }
}

/// A sign without its color
unsafe fn paint_white(theme: HTHEME, dc: HDC, part: i32, state: i32, area: &RECT, clip: *const RECT) -> Option<()> {
    unsafe {
        paint_picture(dc, area, clip, |side, w, h, pixels| {
            let real: ThemeFn = core::mem::transmute(THEME.load(Relaxed));
            let done = real(theme, side, part, state, &RECT { left: 0, top: 0, right: w, bottom: h }, core::ptr::null()).is_ok();
            let _ = GdiFlush();
            pixels.iter_mut().for_each(|pixel| *pixel = [pixel[3]; 4]);
            done
        })
    }
}

/// Copies a picture that's made on the side, unless `make` changes its mind. It gets the size, and the
/// pixels: blue, green, red, and how much they hide of what's behind.
unsafe fn paint_picture(dc: HDC, area: &RECT, clip: *const RECT, make: impl FnOnce(HDC, i32, i32, &mut [[u8; 4]]) -> bool) -> Option<()> {
    const COPY: u32 = 0x00CC0020;
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    unsafe {
        let is_wanted = on_the_side(dc, w, h, |side, pixels| {
            if !make(side, w, h, pixels) {
                return false;
            }
            let mut to = *area;
            if let Some(clip) = clip.as_ref() {
                to = RECT { left: to.left.max(clip.left), top: to.top.max(clip.top), right: to.right.min(clip.right), bottom: to.bottom.min(clip.bottom) };
            }
            if to.right > to.left && to.bottom > to.top {
                let _ = BitBlt(dc, to.left, to.top, to.right - to.left, to.bottom - to.top, side, to.left - area.left, to.top - area.top, COPY);
            }
            true
        })?;
        is_wanted.then_some(())
    }
}

/// Gives `work` a small picture of its own to paint on, which starts out empty.
unsafe fn on_the_side<T>(dc: HDC, w: i32, h: i32, work: impl FnOnce(HDC, &mut [[u8; 4]]) -> T) -> Option<T> {
    const MOST: i32 = 1 << 22;
    if w <= 0 || h <= 0 || w.checked_mul(h).is_none_or(|size| size > MOST) {
        return None;
    }
    unsafe {
        let mut about = BITMAPINFO::default();
        about.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut pixels = core::ptr::null_mut();
        let picture = CreateDIBSection(dc, &about, 0, &mut pixels, core::ptr::null_mut(), 0);
        if picture.is_null() || pixels.is_null() {
            return None;
        }
        let side = CreateCompatibleDC(dc);
        let before = SelectObject(side, picture as _);
        let result = work(side, core::slice::from_raw_parts_mut(pixels as *mut [u8; 4], (w * h) as usize));
        SelectObject(side, before);
        let _ = DeleteDC(side);
        let _ = DeleteObject(picture as _);
        Some(result)
    }
}

unsafe extern "system" fn theme(theme: HTHEME, dc: HDC, part: i32, state: i32, area: *const RECT, clip: *const RECT) -> HRESULT {
    unsafe {
        let real: ThemeFn = core::mem::transmute(THEME.load(Relaxed));
        if paint_bar(theme, dc, part, state, area, clip).is_some() || paint_on_glass(theme, dc, part, state, area, clip) { HRESULT(0) } else { real(theme, dc, part, state, area, clip) }
    }
}

/// The first fields of what `DrawThemeBackgroundEx` can be told
#[repr(C)]
struct PaintOptions {
    size: u32,
    uses: u32,
    clip: RECT,
}

unsafe extern "system" fn theme_ex(theme: HTHEME, dc: HDC, part: i32, state: i32, area: *const RECT, options: *const PaintOptions) -> HRESULT {
    const HAS_CLIP: u32 = 1;
    unsafe {
        let real: ThemeExFn = core::mem::transmute(THEME_EX.load(Relaxed));
        let clip = options.as_ref().filter(|o| o.uses & HAS_CLIP != 0).map_or(core::ptr::null(), |o| &o.clip as *const RECT);
        if paint_bar(theme, dc, part, state, area, clip).is_some() || paint_on_glass(theme, dc, part, state, area, clip) { HRESULT(0) } else { real(theme, dc, part, state, area, options as _) }
    }
}
