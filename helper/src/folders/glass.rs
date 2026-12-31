//! Puts glass behind Explorer's windows, and keeps track of which ones have it.

use super::{class, dark, look, lock, on_thread_of, paint, tasks, thread_of, top, top_of, windows_in};
use crate::{
    log,
    notes::{FolderLook, extra, glass, window as which},
    safely,
    windows::*,
};
use core::ffi::c_void;
use std::{
    cell::Cell,
    collections::HashMap,
    sync::{Mutex, atomic::{AtomicPtr, AtomicU32, Ordering::{Relaxed, SeqCst}}},
};
use windows_core::*;

/// What a thread paints
#[derive(Clone, Copy, PartialEq)]
pub enum Paints {
    /// Windows that aren't ours to change
    Other,
    /// Glass, on a window that was dark already
    Glass,
    /// Glass, on a window that was light before
    GlassOnLight,
}

struct Window {
    was_light: bool,
    /// The threads that paint what's in it
    threads: Vec<u32>,
}

/// The windows that are glass now
static GLASS: Mutex<Option<HashMap<usize, Window>>> = Mutex::new(None);
/// The threads with a page of the Control Panel in a window for folders
static LIGHT_PAGES: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// Goes up with every change to that list
static CHANGES: AtomicU32 = AtomicU32::new(1);

thread_local! {
    /// The number of the last change this thread saw, and what it paints
    static MINE: Cell<(u32, Paints)> = const { Cell::new((0, Paints::Other)) };
    /// A page of the Control Panel is open here, in a window for folders. Those pages are always light.
    static HAS_LIGHT_PAGE: Cell<bool> = const { Cell::new(false) };
}

/// What this thread paints. This runs for almost everything Explorer paints, so it only looks at the list if that has
/// changed.
pub fn paints() -> Paints {
    let now = CHANGES.load(SeqCst);
    let (seen, mine) = MINE.get();
    if seen == now {
        return mine;
    }
    let me = unsafe { GetCurrentThreadId() };
    let mine = match lock(&GLASS).iter().flat_map(|all| all.values()).find(|window| window.threads.contains(&me)) {
        Some(window) if window.was_light || HAS_LIGHT_PAGE.get() => Paints::GlassOnLight,
        Some(_) => Paints::Glass,
        None => Paints::Other,
    };
    MINE.set((now, mine));
    mine
}

pub fn is_glass_thread() -> bool {
    paints() != Paints::Other
}

/// The window of this thread is about to paint a page of the Control Panel.
pub fn found_light_page() {
    if paints() != Paints::Glass || HAS_LIGHT_PAGE.replace(true) {
        return;
    }
    MINE.set((0, Paints::Other)); // look again
    let me = unsafe { GetCurrentThreadId() };
    log!("a light page on {me}");
    lock(&LIGHT_PAGES).push(me);
    // It's painting right now, so the rest has to wait.
    std::thread::spawn(move || {
        safely("a light page", || {
            for window in windows_in(None).into_iter().filter(|&w| has(w)) {
                let parts = parts_of(window, me);
                if let Some(&first) = parts.first() {
                    on_thread_of(first, &mut || parts.iter().for_each(|&part| dark::put_on(part)));
                    redraw(window);
                }
            }
            Ok(())
        })
    });
}

/// What's in a window and belongs to one thread
fn parts_of(window: HWND, thread: u32) -> Vec<HWND> {
    windows_in(Some(window)).into_iter().filter(|&w| thread_of(w) == thread).collect()
}

/// The next page may be a normal folder.
fn forget_light_page() {
    if HAS_LIGHT_PAGE.replace(false) {
        let me = unsafe { GetCurrentThreadId() };
        lock(&LIGHT_PAGES).retain(|&thread| thread != me);
        MINE.set((0, Paints::Other));
    }
}

/// Which of your choices a whole window belongs to, or nothing if it's not one of those.
fn sort(window: HWND) -> i32 {
    match class(window).as_str() {
        // The Control Panel is a folder window too, but with the top of Windows 10. A new window may have neither yet.
        "CabinetWClass" => windows_in(Some(window))
            .into_iter()
            .find_map(|w| match class(w).as_str() {
                TOP_BAR => Some(which::FOLDERS),
                "ReBarWindow32" => Some(which::CONTROL_PANEL),
                _ => None,
            })
            .unwrap_or(which::FOLDERS | which::CONTROL_PANEL),
        "#32770" | "OperationStatusWindow" => which::DIALOGS,
        "TaskManagerWindow" => which::TASK_MANAGER,
        _ => 0,
    }
}

fn is_wanted(window: HWND, look: &FolderLook) -> bool {
    let sort = sort(window);
    look.has_glass() && sort != 0 && sort & look.windows == sort && if sort == which::TASK_MANAGER { has_dark_title(window) } else { is_dark() }
}

/// Task Manager can be light or dark on its own.
fn has_dark_title(window: HWND) -> bool {
    let mut dark = 0_i32;
    unsafe { DwmGetWindowAttribute(window, DARK_TITLE, &mut dark as *mut _ as _, 4).is_ok() && dark != 0 }
}

/// With a light theme there's no glass (see `paint`).
pub fn is_dark() -> bool {
    const CURRENT_USER: HKEY = 0x80000001_u32 as i32 as isize as HKEY;
    const NUMBER: u32 = 0x10;
    let (mut light, mut size) = (0_u32, 4);
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    unsafe { RegGetValueW(CURRENT_USER, key, w!("AppsUseLightTheme"), NUMBER, core::ptr::null_mut(), &mut light as *mut _ as _, &mut size) == 0 && light == 0 }
}

/// Gives every open window the glass it should have. Returns how many have it now.
pub fn draw(look: FolderLook) -> i32 {
    let paints = look.has_glass() || look.has(extra::ROUND_BARS);
    if paints {
        paint::start();
    }
    let had: Vec<usize> = lock(&GLASS).iter().flat_map(|all| all.keys().copied()).collect();
    let open = windows_in(None);
    let mut count = 0;
    let mut need_time = Vec::new();
    for window in open {
        if is_wanted(window, &look) {
            if put_on(window, &look) {
                need_time.push(window);
            }
            count += 1;
        } else if had.contains(&(window as usize)) && take_off(window) {
            need_time.push(window);
        }
    }
    if !need_time.is_empty() {
        // Going from light to dark controls or back takes them a moment, and some parts stay as they were.
        std::thread::sleep(std::time::Duration::from_millis(250));
        need_time.into_iter().for_each(redraw);
    }
    if !paints {
        paint::stop();
    }
    if paint::round_bars(look.has(extra::ROUND_BARS)) {
        windows_in(None).into_iter().filter(|&w| dark::is_folder(w)).for_each(redraw);
    }
    top::set(count > 0 && look.has(extra::TOP_BAR));
    count
}

/// Properties windows and the Control Panel are light even with a dark theme, so those need more than glass.
fn needs_dark(window: HWND) -> bool {
    sort(window) == which::DIALOGS || sort(window) != which::TASK_MANAGER && !windows_in(Some(window)).into_iter().any(|w| class(w) == TOP_BAR)
}

pub fn window_came(window: HWND, is_shown: bool) {
    let look = look();
    if look.has(extra::ROUND_BARS) && class(window) == "SHELLDLL_DefView" {
        paint::start();
    }
    if !look.has_glass() {
        return;
    }
    let top = top_of(window);
    if top.is_null() || !is_wanted(top, &look) {
        return;
    }
    if top == window {
        paint::start(); // this may be the first one that needs some module
        put_on(window, &look);
    } else {
        if !is_shown && matches!(class(window).as_str(), "DUIViewWndClassName" | "SHELLDLL_DefView") {
            forget_light_page();
        }
        // Tabs have threads of their own.
        let me = thread_of(window);
        let mut glass = lock(&GLASS);
        match glass.as_mut().and_then(|all| all.get_mut(&(top as usize))) {
            Some(known) if !known.threads.contains(&me) => {
                known.threads.push(me);
                CHANGES.fetch_add(1, SeqCst);
                drop(glass);
                if is_shown {
                    redraw(window);
                }
            }
            Some(_) => drop(glass),
            // It wasn't clear before what kind of window this is.
            None => {
                drop(glass);
                put_on(top, &look);
            }
        }
        if matches!(class(window).as_str(), TOP_BAR | TASK_PAGES) && look.has(extra::TOP_BAR) {
            top::set(true);
        } else if sort(top) == which::DIALOGS || is_shown && needs_dark(top) {
            dark::put_on(window);
        }
    }
}

/// The part of a folder window with the tabs, the address bar and the buttons
const TOP_BAR: &str = "Microsoft.UI.Content.DesktopChildSiteBridge";
/// The same in Task Manager. It makes these once, when it opens.
const TASK_PAGES: &str = "Windows.UI.Composition.DesktopWindowContentBridge";

pub fn has(window: HWND) -> bool {
    lock(&GLASS).as_ref().is_some_and(|all| all.contains_key(&(window as usize)))
}

pub fn window_went(window: HWND) {
    let mut glass = lock(&GLASS);
    if glass.as_mut().is_some_and(|all| all.remove(&(window as usize)).is_some()) {
        CHANGES.fetch_add(1, SeqCst);
    }
}

/// Returns true if the window was light.
fn put_on(window: HWND, look: &FolderLook) -> bool {
    let mut threads: Vec<u32> = windows_in(Some(window)).into_iter().map(thread_of).chain([thread_of(window)]).collect();
    threads.sort_unstable();
    threads.dedup();
    log!("glass on {} with {} threads", class(window), threads.len());
    let was_light = needs_dark(window);
    lock(&GLASS).get_or_insert_default().insert(window as usize, Window { was_light, threads });
    CHANGES.fetch_add(1, SeqCst);
    if was_light {
        on_thread_of(window, &mut || dark::put_on_all(window));
    }
    if sort(window) == which::TASK_MANAGER {
        tasks::set_glass(window, true);
    }
    dress(window, look);
    redraw(window);
    was_light
}

/// Asks Windows for the glass itself.
pub fn dress(window: HWND, look: &FolderLook) {
    // The frame has to be everywhere, because Windows draws the three buttons at the top on it.
    extend(window, ALL_FRAME);
    let is_mica = look.glass == glass::MICA;
    set_accent(window, look.glass, look.color);
    set_empty_frame(window, !is_mica);
    set_backdrop(window, if is_mica { BACKDROP_MICA } else { NO_BACKDROP });
    if is_mica {
        // After another kind of glass, it stays black until there's a new frame.
        extend(window, NO_FRAME);
        extend(window, ALL_FRAME);
    }
}

/// Returns true if the window is light again.
fn take_off(window: HWND) -> bool {
    window_went(window);
    let mut is_light = needs_dark(window);
    if is_light {
        on_thread_of(window, &mut || dark::take_off_all(window));
    }
    let is_tasks = sort(window) == which::TASK_MANAGER;
    let backdrop = if is_light { BACKDROP_AUTO } else if is_tasks { BACKDROP_MICA } else { BACKDROP_TABS };
    if is_tasks {
        tasks::set_glass(window, false);
    }
    let light_pages = lock(&LIGHT_PAGES).clone();
    for parts in light_pages.into_iter().map(|thread| parts_of(window, thread)) {
        if let Some(&first) = parts.first() {
            on_thread_of(first, &mut || {
                forget_light_page();
                parts.iter().for_each(|&part| dark::take_off(part));
            });
            is_light = true;
        }
    }
    set_accent(window, glass::NONE, 0);
    set_empty_frame(window, false);
    if is_tasks {
        set_frame_color(window, NO_COLOR); // it never has one
    }
    set_backdrop(window, backdrop);
    if is_tasks {
        // Its frame covers everything from the top down. Windows does this again whenever it gets another size.
        const ALL_THE_WAY_DOWN: i32 = 1111;
        extend_by(window, &MARGINS { cyTopHeight: ALL_THE_WAY_DOWN, ..Default::default() });
    } else {
        extend(window, NO_FRAME);
    }
    // Explorer puts its own frame back when it hears this.
    const COMPOSITION_CHANGED: u32 = 0x031E;
    unsafe { _ = PostMessageW(window, COMPOSITION_CHANGED, 0, 0) };
    redraw(window);
    is_light
}

// ---- What Windows draws behind a window ----

pub const DARK_TITLE: u32 = 20;
const BACKDROP: u32 = 38;
const FRAME_COLOR: u32 = 35;
/// What only we may set on a window that's glass
pub const OURS: [u32; 2] = [BACKDROP, FRAME_COLOR];

const BACKDROP_AUTO: i32 = 0;
const NO_BACKDROP: i32 = 1;
const BACKDROP_MICA: i32 = 2;
/// What folders have normally
const BACKDROP_TABS: i32 = 4;

fn set_backdrop(window: HWND, kind: i32) {
    unsafe { _ = DwmSetWindowAttribute(window, BACKDROP, &kind as *const _ as _, 4) };
}

const NO_COLOR: u32 = 0xFFFFFFFE;
const NORMAL_COLOR: u32 = 0xFFFFFFFF;

fn set_frame_color(window: HWND, color: u32) {
    unsafe { _ = DwmSetWindowAttribute(window, FRAME_COLOR, &color as *const _ as _, 4) };
}

/// A frame normally has a color of its own, which hides an accent. This takes the color out, and tells Windows that
/// it may look through what's left.
fn set_empty_frame(window: HWND, on: bool) {
    const ENABLE: u32 = 1;
    const HAS_REGION: u32 = 2;
    set_frame_color(window, if on { NO_COLOR } else { NORMAL_COLOR });
    unsafe {
        // Blurs nothing, because the region is empty.
        let region = if on { CreateRectRgn(0, 0, -1, -1) } else { core::ptr::null_mut() };
        let behind = DWM_BLURBEHIND { dwFlags: if on { ENABLE | HAS_REGION } else { ENABLE }, fEnable: on.into(), hRgnBlur: region, fTransitionOnMaximized: false.into() };
        let _ = DwmEnableBlurBehindWindow(window, &behind);
        if on {
            let _ = DeleteObject(region as _);
        }
    }
}

const ALL_FRAME: i32 = -1;
const NO_FRAME: i32 = 0;

fn extend(window: HWND, by: i32) {
    extend_by(window, &MARGINS { cxLeftWidth: by, cxRightWidth: by, cyTopHeight: by, cyBottomHeight: by });
}

fn extend_by(window: HWND, margins: &MARGINS) {
    unsafe { _ = DwmExtendFrameIntoClientArea(window, margins) };
}

/// An older way to ask for glass. Unlike the backdrops it can have any color, and it stays when you use another window.
fn set_accent(window: HWND, glass: i32, color: u32) {
    #[repr(C)]
    struct Accent {
        kind: i32,
        flags: u32,
        /// How strong, blue, green, red
        color: u32,
        animation: u32,
    }
    #[repr(C)]
    struct Attribute {
        what: u32,
        data: *const Accent,
        size: usize,
    }
    type Set = unsafe extern "system" fn(HWND, *const Attribute) -> BOOL;
    static SET: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
    const ACCENT: u32 = 19;
    const USE_COLOR: u32 = 2;
    // There's a 3 that also sounds like blur, but new versions of Windows only paint black for it. With 4, the same
    // flag that means "use the color" elsewhere switches to a darker kind.
    let (kind, flags) = match glass {
        glass::CLEAR => (2, USE_COLOR),
        glass::BLUR => (4, 0),
        glass::DEEP => (4, USE_COLOR),
        glass::SOLID => (1, USE_COLOR),
        _ => (0, 0),
    };
    unsafe {
        if SET.load(Relaxed).is_null() {
            let Some(found) = GetProcAddress(GetModuleHandleW(w!("user32.dll")), s!("SetWindowCompositionAttribute")) else { return };
            SET.store(found as _, Relaxed);
        }
        let set: Set = core::mem::transmute(SET.load(Relaxed));
        let [b, g, r, mut a] = color.to_le_bytes();
        match glass {
            glass::BLUR | glass::DEEP => a = a.max(1), // nothing at all turns these off
            glass::SOLID => a = 255,
            _ => {}
        }
        let accent = Accent { kind, flags, color: u32::from_le_bytes([r, g, b, a]), animation: 0 };
        let _ = set(window, &Attribute { what: ACCENT, data: &accent, size: size_of::<Accent>() });
    }
}

pub fn redraw(window: HWND) {
    const ALL: u32 = 0x1 | 0x4 | 0x80 | 0x400; // the whole window, background, everything in it, and the frame
    unsafe { _ = RedrawWindow(window, core::ptr::null(), core::ptr::null_mut(), ALL) };
}
