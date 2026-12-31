//! See-through windows for the programs you pick. Windows can do this for any window, so nothing goes into those
//! programs. Every window we change gets a mark, so it can go back to normal later, even after a crash.

use crate::system;
use serde::{Deserialize, Serialize};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
        UI::WindowsAndMessaging::*,
    },
    core::*,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Apps {
    pub is_on: bool,
    /// How much you see through them, from 0 to 1
    pub see_through: f64,
    /// Such as "discord.exe", always in small letters
    pub names: Vec<String>,
}

pub const MOST: f64 = 0.6;

impl Default for Apps {
    fn default() -> Self {
        Self { is_on: false, see_through: 0.12, names: Vec::new() }
    }
}

impl Apps {
    pub fn has(&self, name: &str) -> bool {
        self.names.iter().any(|n| n == name)
    }

    pub fn switch(&mut self, name: &str) {
        match self.names.iter().position(|n| n == name) {
            Some(at) => _ = self.names.remove(at),
            None => self.names.push(name.to_string()),
        }
        self.names.sort();
    }

    /// Changes every open window, and puts back the ones that aren't picked anymore.
    pub fn apply(&self) {
        for window in windows() {
            self.apply_to(window);
        }
    }

    pub fn apply_to(&self, window: HWND) {
        let is_wanted = self.is_on && is_real(window) && name_of(window).is_some_and(|name| self.has(&name));
        if is_wanted {
            put_on(window, self.see_through);
        } else {
            take_off(window);
        }
    }
}

/// Our mark. The number says whether the window could be see-through before we came.
const MARK: PCWSTR = w!("GlowUI.SeeThrough");
const WAS_PLAIN: isize = 1;
const WAS_LAYERED: isize = 2;

fn put_on(window: HWND, see_through: f64) {
    let strength = ((1.0 - see_through.clamp(0.0, MOST)) * 255.0).round() as u8;
    unsafe {
        if GetPropW(window, MARK).is_invalid() {
            let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
            let was_layered = style & WS_EX_LAYERED.0 as isize != 0;
            if was_layered && GetLayeredWindowAttributes(window, None, None, None).is_err() {
                return; // it draws its own see-through parts, and this would break it
            }
            if SetPropW(window, MARK, Some(HANDLE((if was_layered { WAS_LAYERED } else { WAS_PLAIN }) as _))).is_err() {
                return; // it was started as administrator
            }
            SetWindowLongPtrW(window, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
        }
        let _ = SetLayeredWindowAttributes(window, COLORREF(0), strength, LWA_ALPHA);
    }
}

fn take_off(window: HWND) {
    unsafe {
        let mark = GetPropW(window, MARK);
        if mark.is_invalid() {
            return;
        }
        let _ = SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA);
        if mark.0 as isize == WAS_PLAIN {
            let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
            SetWindowLongPtrW(window, GWL_EXSTYLE, style & !(WS_EX_LAYERED.0 as isize));
        }
        let _ = RemovePropW(window, MARK);
    }
}

/// A program to pick
#[derive(Clone, Debug, PartialEq)]
pub struct App {
    pub name: String,
    /// What the program calls itself
    pub title: String,
}

impl App {
    /// One that isn't open, so only its name is known
    pub fn closed(name: &str) -> Self {
        Self { name: name.to_string(), title: nice(name) }
    }
}

/// The programs that have a window open now. File Explorer isn't in it, because that has glass of its own.
pub fn open_now() -> Vec<App> {
    const LONGEST: usize = 26;
    let mut apps: Vec<App> = Vec::new();
    for window in windows().into_iter().filter(|&w| is_real(w)) {
        let Some(name) = name_of(window).filter(|name| !apps.iter().any(|a| a.name == *name)) else { continue };
        let title = system::program_path(process_of(window)).and_then(|path| system::title_of_program(&path));
        let title = title.filter(|t| t.chars().count() <= LONGEST).unwrap_or_else(|| nice(&name));
        apps.push(App { name, title });
    }
    apps
}

/// "discord.exe" becomes "Discord".
fn nice(name: &str) -> String {
    let name = name.strip_suffix(".exe").unwrap_or(name);
    let mut letters = name.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

fn name_of(window: HWND) -> Option<String> {
    const NEVER: [&str; 10] = [
        "explorer.exe",
        // Draws the edge of Settings and of apps from the Store
        "applicationframehost.exe",
        "glowui.exe",
        "shellhost.exe",
        "searchhost.exe",
        "startmenuexperiencehost.exe",
        "shellexperiencehost.exe",
        "textinputhost.exe",
        "lockapp.exe",
        "systemsettings.exe",
    ];
    let name = system::program_name(process_of(window))?.to_lowercase();
    (!NEVER.contains(&name.as_str())).then_some(name)
}

fn process_of(window: HWND) -> u32 {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process
}

/// A window you'd see in the taskbar.
fn is_real(window: HWND) -> bool {
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        IsWindowVisible(window).as_bool()
            && cloaked == 0
            && style & WS_EX_TOOLWINDOW.0 == 0
            && GetWindowTextLengthW(window) > 0
            && (GetWindow(window, GW_OWNER).is_err() || style & WS_EX_APPWINDOW.0 != 0)
    }
}

fn windows() -> Vec<HWND> {
    unsafe extern "system" fn each(window: HWND, list: LPARAM) -> BOOL {
        unsafe { (*(list.0 as *mut Vec<HWND>)).push(window) };
        true.into()
    }
    let mut list = Vec::new();
    unsafe { _ = EnumWindows(Some(each), LPARAM(&mut list as *mut _ as isize)) };
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_and_names() {
        let mut apps = Apps::default();
        apps.switch("discord.exe");
        apps.switch("code.exe");
        assert_eq!(apps.names, ["code.exe", "discord.exe"]);
        apps.switch("discord.exe");
        assert!(apps.has("code.exe") && !apps.has("discord.exe"));
        assert_eq!(nice("discord.exe"), "Discord");
    }
}
