//! What's different about Task Manager. The table with all the programs is made like the files in a folder window, and
//! everything around it out of pieces with names, like the top of one. Those are in the same place: the table is a window
//! of its own on top of an empty page.

use super::{class, glass, on_thread_of, top, windows_in};
use crate::{safely, windows::*};
use core::ffi::c_void;
use std::{
    cell::RefCell,
    sync::atomic::{AtomicPtr, Ordering::Relaxed},
};
use windows_core::*;

const TABLE: &str = "NativeHWNDHost";
const MORE_STYLE: i32 = -20;
const LAYERED: isize = 0x80000;
const BY_COLOR: u32 = 1;
const BY_STRENGTH: u32 = 2;

type SetLayeredFn = unsafe extern "system" fn(HWND, u32, u8, u32) -> BOOL;
pub static SET_LAYERED: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());

/// The table is a window that can fade in and out. Windows shows black as black in those, so on glass it can only be
/// one while it's fading.
pub fn set_glass(window: HWND, on: bool) {
    for table in windows_in(Some(window)).into_iter().filter(|&w| class(w) == TABLE) {
        on_thread_of(table, &mut || unsafe {
            let style = GetWindowLongPtrW(table, MORE_STYLE);
            if (style & LAYERED == 0) != on {
                SetWindowLongPtrW(table, MORE_STYLE, style ^ LAYERED);
                if !on {
                    forget_places();
                    let _ = SetLayeredWindowAttributes(table, 0xFFFFFF, 255, BY_STRENGTH);
                }
            }
        });
    }
}

/// Task Manager wants to change how see-through the table is.
pub unsafe extern "system" fn set_layered(window: HWND, color: u32, strength: u8, how: u32) -> BOOL {
    unsafe {
        let real: SetLayeredFn = core::mem::transmute(SET_LAYERED.load(Relaxed));
        if class(window) != TABLE || !glass::has(super::top_of(window)) {
            return real(window, color, strength, how);
        }
        if strength < 255 {
            return real(window, 0, strength, BY_COLOR | BY_STRENGTH);
        }
        let style = GetWindowLongPtrW(window, MORE_STYLE);
        if style & LAYERED != 0 {
            SetWindowLongPtrW(window, MORE_STYLE, style & !LAYERED);
            glass::redraw(super::top_of(window));
        }
        true.into()
    }
}

// ---- The pages around the table ----

thread_local! {
    /// The places where pages come and go
    static PLACES: RefCell<Vec<(Weak<IInspectable>, EventRevoker)>> = const { RefCell::new(Vec::new()) };
}

pub const PLACE: &str = "Frame";

/// Every page is a new one, so this makes each of them see-through as soon as it's there.
pub fn found_place(place: IInspectable) -> Result<()> {
    PLACES.with_borrow_mut(|all| {
        all.retain(|(place, _)| place.upgrade().is_some());
        if all.iter().any(|(known, _)| known.upgrade().as_ref() == Some(&place)) {
            return Ok(());
        }
        let listening = place.cast::<IFrame>()?.Navigated(|_, event| {
            safely("a new page", || {
                let page: UserControl = event.ok()?.Content()?.cast()?;
                let back: UIElement = page.cast::<IUserControl>()?.Content()?;
                if is_background(&back) {
                    top::clear_here(&back.cast()?)?;
                }
                Ok(())
            });
        })?;
        all.push((place.downgrade()?, listening));
        Ok(())
    })
}

/// Runs on the thread of the window.
fn forget_places() {
    PLACES.take();
}

/// True for the plain dark backgrounds of its pages. They have no names.
pub fn is_background(piece: &impl Interface) -> bool {
    let color = || -> Result<Color> { piece.cast::<IPanel>()?.Background()?.cast::<SolidColorBrush>()?.Color() };
    color().is_ok_and(|c| {
        let (most, least) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
        c.a != 0 && most <= 0x40 && most - least <= 4
    })
}
