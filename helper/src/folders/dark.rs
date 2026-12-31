//! Dark controls for the windows that are still light when Windows is dark: Properties, copying and the Control Panel.
//! Windows has a dark version of every control. It just doesn't use them there yet.

use super::{class, lock, top_of, windows_in};
use crate::windows::*;
use std::{collections::HashMap, sync::Mutex};
use windows_core::*;

/// Dialogs that ask us for their colors, and what answered them before
static ANSWERED: Mutex<Option<HashMap<usize, isize>>> = Mutex::new(None);

/// The names of the themes our windows had. Explorer gives some of them one of its own.
static THEMED: Mutex<Option<HashMap<usize, [Option<HSTRING>; 2]>>> = Mutex::new(None);

const TEXT: u32 = 0xFFFFFF;

/// Windows keeps both names with the window, but has no function to ask for them.
fn theme_now(window: HWND) -> [Option<HSTRING>; 2] {
    const NAME: usize = 43280;
    const PARTS: usize = 43281;
    [NAME, PARTS].map(|which| {
        let mut text = [0_u16; 128];
        let atom = unsafe { GetPropW(window, PCWSTR(which as _)) } as usize as u16;
        let length = if atom == 0 { 0 } else { unsafe { GlobalGetAtomNameW(atom, PWSTR(text.as_mut_ptr()), text.len() as i32) } };
        crate::log!("{} has theme {which}: {atom:X} {}", class(window), String::from_utf16_lossy(&text[..length as usize]));
        (length > 0).then(|| HSTRING::from_wide(&text[..length as usize]))
    })
}

/// This window is gone, and Windows can use its number again.
pub fn window_went(window: HWND) {
    if let Some(all) = lock(&THEMED).as_mut() {
        all.remove(&(window as usize));
    }
}

/// Runs on the thread of the window.
pub fn put_on_all(window: HWND) {
    title(window, true);
    put_on(window);
    windows_in(Some(window)).into_iter().for_each(put_on);
}

pub fn take_off_all(window: HWND) {
    title(window, false);
    windows_in(Some(window)).into_iter().chain([window]).for_each(take_off);
}

fn title(window: HWND, dark: bool) {
    if is_folder(window) {
        return; // that one is always right
    }
    const DARK_TITLE: u32 = 20;
    let dark = dark as i32;
    unsafe { _ = DwmSetWindowAttribute(window, DARK_TITLE, &dark as *const _ as _, 4) };
}

/// The Control Panel is a folder window too. Its top is dark already, only the page isn't.
pub fn is_folder(window: HWND) -> bool {
    class(top_of(window)) == "CabinetWClass"
}

/// The name of the dark version of a control
fn theme_of(window: HWND, class: &str) -> Option<PCWSTR> {
    match class {
        "DirectUIHWND" => Some(w!("DarkMode_Explorer")),
        _ if is_folder(window) => None,
        "Button" | "ComboBox" | "Edit" | "SysHeader32" | "SysLink" | "SysListView32" | "ListBox" | "ComboLBox" | "msctls_progress32" | "ScrollBar"
        | "msctls_updown32" | "Static" | "SysTabControl32" | "ToolbarWindow32" | "SysTreeView32" => Some(w!("DarkMode_DarkTheme")),
        _ => None,
    }
}

pub fn put_on(window: HWND) {
    let class = class(window);
    if let Some(theme) = theme_of(window, &class) {
        lock(&THEMED).get_or_insert_default().entry(window as usize).or_insert_with(|| theme_now(window));
        unsafe { _ = SetWindowTheme(window, theme, PCWSTR::null()) };
    }
    match class.as_str() {
        "#32770" => {
            const OFF: u32 = 1;
            unsafe { _ = EnableThemeDialogTexture(window, OFF) }; // the light background of a page with tabs
            answer_for(window);
        }
        "Static" if is_line(window) => edge(window, false),
        "SysListView32" if !is_folder(window) => {
            const SET_BACKGROUND: u32 = 0x1001;
            const SET_TEXT: u32 = 0x1024;
            const SET_TEXT_BACKGROUND: u32 = 0x1026;
            const NONE: isize = 0xFFFFFFFF;
            unsafe {
                SendMessageW(window, SET_BACKGROUND, 0, 0);
                SendMessageW(window, SET_TEXT, 0, TEXT as isize);
                SendMessageW(window, SET_TEXT_BACKGROUND, 0, NONE);
            }
        }
        "SysTreeView32" if !is_folder(window) => {
            const SET_BACKGROUND: u32 = 0x111D;
            const SET_TEXT: u32 = 0x111E;
            unsafe {
                SendMessageW(window, SET_BACKGROUND, 0, 0);
                SendMessageW(window, SET_TEXT, 0, TEXT as isize);
            }
        }
        _ => {}
    }
}

pub fn take_off(window: HWND) {
    let class = class(window);
    if theme_of(window, &class).is_some() {
        let before = lock(&THEMED).as_mut().and_then(|all| all.remove(&(window as usize))).unwrap_or_default();
        let [name, parts] = before.each_ref().map(|name| name.as_ref().map_or(PCWSTR::null(), |name| PCWSTR(name.as_ptr())));
        unsafe { _ = SetWindowTheme(window, name, parts) };
    }
    if class == "Static" && is_line(window) && !unsafe { RemovePropW(window, HAD_EDGE) }.is_null() {
        edge(window, true);
    }
    if class == "#32770" {
        const PLAIN: u32 = 2;
        const TABS: u32 = 6;
        const PARENT: u32 = 1;
        unsafe {
            // The window it's in. "GetParent" would also give the one that opened it.
            let around = GetAncestor(window, PARENT);
            let is_page = !FindWindowExW(around, core::ptr::null_mut(), w!("SysTabControl32"), PCWSTR::null()).is_null();
            let _ = EnableThemeDialogTexture(window, if is_page { TABS } else { PLAIN });
        }
        stop_answering(window);
    }
}

// ---- The lines between the parts of a dialog ----

/// Marks a line that we changed
const HAD_EDGE: PCWSTR = w!("GlowUI.HadEdge");

fn is_line(window: HWND) -> bool {
    const STYLE: i32 = -16;
    const KIND: isize = 0x1F;
    const LYING: isize = 0x10;
    const STANDING: isize = 0x11;
    matches!(unsafe { GetWindowLongPtrW(window, STYLE) } & KIND, LYING | STANDING)
}

/// A line is really an empty window with an edge around it, and Windows only has white for that. Without the edge
/// it has a background, and we choose the color of that.
fn edge(window: HWND, on: bool) {
    const MORE_STYLE: i32 = -20;
    const EDGE: isize = 0x20000;
    const ONLY_FRAME: u32 = 0x1 | 0x2 | 0x4 | 0x10 | 0x20;
    unsafe {
        let style = GetWindowLongPtrW(window, MORE_STYLE);
        if (style & EDGE != 0) != on {
            SetWindowLongPtrW(window, MORE_STYLE, style ^ EDGE);
            if !on {
                let _ = SetPropW(window, HAD_EDGE, 1 as _);
            }
            let _ = SetWindowPos(window, core::ptr::null_mut(), 0, 0, 0, 0, ONLY_FRAME);
        }
    }
}

// ---- Colors ----

const PROCEDURE: i32 = -4;

/// Controls ask the dialog they're in for their colors. From now on we answer.
fn answer_for(window: HWND) {
    let mut all = lock(&ANSWERED);
    let all = all.get_or_insert_default();
    if !all.contains_key(&(window as usize)) {
        let before = unsafe { SetWindowLongPtrW(window, PROCEDURE, on_message as *const () as isize) };
        if before != 0 {
            all.insert(window as usize, before);
        }
    }
}

fn stop_answering(window: HWND) {
    let mut all = lock(&ANSWERED);
    let Some(all) = all.as_mut() else { return };
    // If someone else came after us, we have to stay in between. Then we only pass everything on.
    if unsafe { GetWindowLongPtrW(window, PROCEDURE) } == on_message as *const () as isize
        && let Some(before) = all.remove(&(window as usize))
    {
        unsafe { SetWindowLongPtrW(window, PROCEDURE, before) };
    }
}

unsafe extern "system" fn on_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    const DESTROYED: u32 = 0x0082;
    const ERASE: u32 = 0x0014;
    const EDIT_COLOR: u32 = 0x0133;
    const STATIC_COLOR: u32 = 0x0138;
    const DEFAULT_DIALOG: u32 = 0x0136;
    const SCROLL_BAR_COLOR: u32 = 0x0137;
    let before = lock(&ANSWERED).as_ref().and_then(|all| all.get(&(window as usize)).copied());
    unsafe {
        if message == DESTROYED {
            lock(&ANSWERED).as_mut().and_then(|all| all.remove(&(window as usize)));
        }
        let Some(before) = before else { return DefWindowProcW(window, message, w, l) };
        let pass_on = || CallWindowProcW(core::mem::transmute::<isize, WNDPROC>(before), window, message, w, l);
        if !super::glass::is_glass_thread() {
            return pass_on();
        }
        match message {
            EDIT_COLOR..=STATIC_COLOR if message != SCROLL_BAR_COLOR => {
                let dc = w as HDC;
                // Let the dialog have its say first, because some mark things with a color of their own.
                pass_on();
                let own = GetTextColor(dc);
                SetTextColor(dc, if message == DEFAULT_DIALOG { TEXT } else { super::paint::lighten(own) });
                SetBkColor(dc, 0);
                if message == STATIC_COLOR && is_line(l as HWND) {
                    return super::paint::line_brush() as LRESULT;
                }
                super::paint::black_brush() as LRESULT
            }
            ERASE => {
                let mut area = RECT::default();
                let _ = GetClientRect(window, &mut area);
                FillRect(w as HDC, &area, super::paint::black_brush());
                1
            }
            _ => pass_on(),
        }
    }
}
