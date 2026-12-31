//! Smooth scrolling. The list in a folder jumps three rows at once when the mouse wheel turns, but it follows its
//! scroll bar for every single pixel. So this takes the wheel, and moves the scroll bar bit by bit instead.

use super::{class, dark::is_folder, lock, look, thread_of, windows_in};
use crate::{log, notes::extra, safely, windows::*};
use std::{
    cell::RefCell,
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicBool, Ordering::SeqCst},
    },
    thread,
    time::{Duration, Instant},
};
use windows_core::*;

const WHEEL: u32 = 0x20A;
/// One click of the mouse wheel
const CLICK: i32 = 120;

/// The threads we listen to, with what Windows gave us to stop again
static HOOKS: Mutex<Vec<(u32, usize)>> = Mutex::new(Vec::new());

pub fn set(on: bool) {
    if on {
        for window in windows_in(None).into_iter().filter(|&w| class(w) == "CabinetWClass") {
            listen_to(thread_of(window));
        }
    } else {
        for (_, hook) in lock(&HOOKS).drain(..) {
            unsafe { _ = UnhookWindowsHookEx(hook as HHOOK) };
        }
    }
}

/// Runs on the thread of the window.
pub fn window_came(window: HWND) {
    if look().has(extra::SMOOTH_SCROLLING) && class(window) == "DirectUIHWND" && is_folder(window) {
        listen_to(thread_of(window));
    }
}

pub fn window_went(window: HWND) {
    if class(window) == "CabinetWClass" {
        // Windows stops by itself when the thread ends. This only forgets about it.
        let thread = thread_of(window);
        let is_last = !windows_in(None).into_iter().any(|w| w != window && thread_of(w) == thread && class(w) == "CabinetWClass");
        if is_last {
            lock(&HOOKS).retain(|&(t, hook)| {
                if t == thread {
                    unsafe { _ = UnhookWindowsHookEx(hook as HHOOK) };
                }
                t != thread
            });
        }
    }
}

fn listen_to(thread: u32) {
    const POSTED_MESSAGES: i32 = 3;
    let mut hooks = lock(&HOOKS);
    if !hooks.iter().any(|&(t, _)| t == thread) {
        let hook = unsafe { SetWindowsHookExW(POSTED_MESSAGES, Some(message_came), super::me() as _, thread) };
        if !hook.is_null() {
            hooks.push((thread, hook as usize));
        }
    }
}

fn frame_message() -> u32 {
    static MESSAGE: LazyLock<u32> = LazyLock::new(|| unsafe { RegisterWindowMessageW(w!("GlowUI.Frame")) });
    *MESSAGE
}

/// Windows calls this for every message, right before Explorer gets it.
unsafe extern "system" fn message_came(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    const TAKEN: usize = 1;
    unsafe {
        if code == 0 && w == TAKEN {
            let message = &mut *(l as *mut MSG);
            let is_ours = match message.message {
                WHEEL => safely("scrolling", || Ok(wheel_turned(message))).unwrap_or(false),
                other if other == frame_message() => {
                    safely("scrolling", || {
                        next_frame();
                        Ok(())
                    });
                    true
                }
                _ => false,
            };
            if is_ours {
                message.message = 0;
            }
        }
        CallNextHookEx(core::ptr::null_mut(), code, w, l)
    }
}

// ---- A scroll bar ----

#[derive(Clone, Copy, PartialEq)]
struct Bar {
    window: HWND,
    is_upright: bool,
}

impl Bar {
    /// The bar of the list a window is in, if there's anything to scroll
    fn of(window: HWND) -> Option<Bar> {
        const STYLE: i32 = -16;
        const UPRIGHT: isize = 1;
        let mut list = window;
        while !list.is_null() && class(list) != "DirectUIHWND" {
            // The folders on the left are a list of their own.
            if class(list) == "SysTreeView32" {
                return None;
            }
            list = unsafe { GetParent(list) };
        }
        if list.is_null() {
            return None;
        }
        let bars = windows_in(Some(list)).into_iter().filter(|&w| unsafe {
            class(w) == "ScrollBar" && IsWindowVisible(w).as_bool() && GetParent(GetParent(w)) == list
        });
        let mut bars: Vec<Bar> = bars.map(|window| Bar { window, is_upright: unsafe { GetWindowLongPtrW(window, STYLE) } & UPRIGHT != 0 }).collect();
        bars.retain(|b| b.end() > b.info().nMin);
        bars.iter().copied().find(|b| b.is_upright).or(bars.first().copied())
    }

    /// How far one click of the wheel goes, counted the way this bar counts. It's as far as in a web browser, or more
    /// or less if Windows is set to a different number of lines.
    fn one_click(self) -> f64 {
        const LINES: u32 = 0x68;
        const NORMAL_LINES: f64 = 3.0;
        const NORMAL_REACH: f64 = 100.0;
        let page = self.info().nPage as f64;
        let mut lines = 3u32;
        unsafe { _ = SystemParametersInfoW(LINES, 0, &mut lines as *mut _ as _, 0) };
        if lines == u32::MAX {
            return page;
        }
        let mut size = RECT::default();
        unsafe { _ = GetClientRect(self.window, &mut size) };
        let length = if self.is_upright { size.bottom } else { size.right }.max(1) as f64;
        let zoom = unsafe { GetDpiForWindow(self.window) } as f64 / 96.0;
        (NORMAL_REACH * zoom * lines as f64 / NORMAL_LINES * page / length).min(page * 0.8)
    }

    fn info(self) -> SCROLLINFO {
        const EVERYTHING: u32 = 0x17;
        const CONTROL: i32 = 2;
        let mut info = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: EVERYTHING, ..Default::default() };
        unsafe { _ = GetScrollInfo(self.window, CONTROL, &mut info) };
        info
    }

    fn place(self) -> i32 {
        self.info().nPos
    }

    /// The last place it can go to
    fn end(self) -> i32 {
        let info = self.info();
        (info.nMax - info.nPage as i32 + 1).max(info.nMin)
    }

    /// The same thing that happens when someone drags the bar.
    fn drag_to(self, place: i32) {
        const DRAGGING: u32 = 5;
        const ONLY_PLACE: u32 = 4;
        const CONTROL: i32 = 2;
        let info = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: ONLY_PLACE, nPos: place, ..Default::default() };
        unsafe { SetScrollInfo(self.window, CONTROL, &info, true.into()) };
        self.tell(DRAGGING, place);
    }

    fn let_go(self) {
        const LET_GO: u32 = 4;
        const FINISHED: u32 = 8;
        self.tell(LET_GO, self.place());
        self.tell(FINISHED, 0);
    }

    fn tell(self, what: u32, place: i32) {
        const SCROLL_SIDEWAYS: u32 = 0x114;
        const SCROLL: u32 = 0x115;
        let message = if self.is_upright { SCROLL } else { SCROLL_SIDEWAYS };
        let what = (place as u16 as usize) << 16 | what as usize;
        unsafe { SendMessageW(GetParent(self.window), message, what, self.window as LPARAM) };
    }
}

// ---- Moving ----

struct Moving {
    bar: Bar,
    list: HWND,
    place: f64,
    speed: f64,
    goal: f64,
    /// Where we left the bar. If it's somewhere else, someone else moved it.
    left_at: i32,
    last: Instant,
    clock: Arc<Clock>,
    /// For the log: when it began, how many pictures there were and how long the slowest took
    begun: Instant,
    frames: u32,
    slowest: Duration,
}

thread_local!(static MOVING: RefCell<Option<Moving>> = const { RefCell::new(None) });

/// Returns true if Explorer shouldn't do anything with the message anymore.
fn wheel_turned(message: &MSG) -> bool {
    const SHIFT_OR_CTRL: usize = 4 | 8;
    let turned = (message.wParam >> 16) as u16 as i16 as i32;
    let look = look();
    // A touchpad sends many small steps and is smooth already.
    if turned == 0 || turned % CLICK != 0 || message.wParam & SHIFT_OR_CTRL != 0 || !look.has(extra::SMOOTH_SCROLLING) || look.scroll_time == 0 {
        return false;
    }
    let Some(bar) = Bar::of(message.hwnd) else { return false };
    let from = bar.place();
    // Turning the wheel towards you goes down.
    let distance = -(turned / CLICK) as f64 * bar.one_click() * look.scroll_reach as f64 / 100.0;
    MOVING.with_borrow_mut(|moving| {
        // While it's still moving, one more click adds to it. The other way turns around at once.
        let old = moving.take().filter(|m| m.bar == bar && m.left_at == from && (m.goal - m.place) * distance > 0.0);
        let mut new = old.unwrap_or_else(|| Moving {
            bar,
            list: unsafe { GetParent(GetParent(bar.window)) },
            place: from as f64,
            speed: 0.0,
            goal: from as f64,
            left_at: from,
            last: Instant::now(),
            clock: Clock::start(message.hwnd),
            begun: Instant::now(),
            frames: 0,
            slowest: Duration::ZERO,
        });
        new.goal += distance;
        *moving = Some(new);
    });
    true
}

fn next_frame() {
    // Explorer may send messages to itself while it scrolls, so nothing is borrowed meanwhile.
    let Some(mut m) = MOVING.take() else { return };
    m.clock.is_waiting.store(false, SeqCst);
    let is_there = unsafe { IsWindow(m.bar.window) }.as_bool() && unsafe { IsWindowVisible(m.bar.window) }.as_bool();
    if !is_there || m.bar.place() != m.left_at {
        return;
    }
    let time = m.last.elapsed().min(Duration::from_millis(50)).as_secs_f64();
    m.last = Instant::now();
    m.goal = m.goal.clamp(m.bar.info().nMin as f64, m.bar.end() as f64);

    // Like a spring that comes to rest without swinging past the goal
    let pull = 6000.0 / look().scroll_time.max(1) as f64;
    let away = m.place - m.goal;
    let push = m.speed + pull * away;
    let fade = (-pull * time).exp();
    m.place = m.goal + (away + push * time) * fade;
    m.speed = (m.speed - pull * push * time) * fade;

    let is_done = (m.place - m.goal).abs() < 0.5 && m.speed.abs() < 30.0;
    if is_done {
        m.place = m.goal;
    }
    let next = m.place.round() as i32;
    if next != m.left_at {
        m.bar.drag_to(next);
        m.left_at = m.bar.place();
        const NOW: u32 = 0x100;
        unsafe { _ = RedrawWindow(m.list, core::ptr::null(), core::ptr::null_mut(), NOW) };
        m.frames += 1;
        m.slowest = m.slowest.max(m.last.elapsed());
    }
    if is_done {
        m.bar.let_go();
        log!("scrolled to {next} in {:?}, {} pictures, the slowest took {:?}", m.begun.elapsed(), m.frames, m.slowest);
    } else {
        MOVING.with_borrow_mut(|moving| {
            moving.get_or_insert(m);
        });
    }
}

/// Asks for a new frame every time the screen can show one.
struct Clock {
    is_waiting: AtomicBool,
}

impl Clock {
    fn start(window: HWND) -> Arc<Clock> {
        let clock = Arc::new(Clock { is_waiting: AtomicBool::new(false) });
        let (mine, window) = (Arc::downgrade(&clock), window as usize);
        thread::spawn(move || {
            // It ends when nobody has the clock anymore.
            while let Some(clock) = mine.upgrade() {
                let window = window as HWND;
                if !unsafe { IsWindow(window) }.as_bool() {
                    return;
                }
                if !clock.is_waiting.swap(true, SeqCst) {
                    unsafe { _ = PostMessageW(window, frame_message(), 0, 0) };
                }
                drop(clock);
                if unsafe { DwmFlush() }.is_err() {
                    thread::sleep(Duration::from_millis(8));
                }
            }
        });
        clock
    }
}
