//! Small choices that Windows has itself, but hides well. Windows keeps them, so we ask it instead of saving a copy.

use crate::system::{self, Value};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::{Shell::*, WindowsAndMessaging::*},
};
use windows::core::{BOOL, w};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Options {
    /// ".txt" after the name of a file
    pub shows_endings: bool,
    pub shows_hidden: bool,
    /// Less space between the rows
    pub is_compact: bool,
    pub has_check_boxes: bool,
    /// Opens in This PC instead of Home
    pub starts_in_this_pc: bool,
    /// The whole right-click menu at once, like in Windows 10
    pub has_old_menu: bool,
}

const CLASSES: &str = if cfg!(feature = "film") { r"Software\GlowUITest\Classes" } else { r"Software\Classes" };
/// Without this, Explorer uses the menu from Windows 10.
const NEW_MENU: &str = "{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}";

fn advanced() -> String {
    format!(r"{}\Explorer\Advanced", system::WINDOWS)
}

fn menu() -> String {
    format!(r"{CLASSES}\CLSID\{NEW_MENU}")
}

impl Options {
    pub fn now() -> Self {
        let key = advanced();
        let is = |name: &str, number: u32| system::read(&key, name) == Some(Value::Number(number));
        Self {
            shows_endings: is("HideFileExt", 0),
            shows_hidden: is("Hidden", 1),
            is_compact: is("UseCompactMode", 1),
            has_check_boxes: is("AutoCheckSelect", 1),
            starts_in_this_pc: is("LaunchTo", 1),
            has_old_menu: system::read(&format!(r"{}\InprocServer32", menu()), "").is_some(),
        }
    }

    /// Only writes what's different from before, so nothing else that you set is touched.
    pub fn apply(self) {
        let before = Self::now();
        let key = advanced();
        let write = |changed: bool, name: &str, number: u32| {
            if changed {
                system::write(&key, name, Value::Number(number));
            }
        };
        write(self.shows_endings != before.shows_endings, "HideFileExt", !self.shows_endings as u32);
        write(self.shows_hidden != before.shows_hidden, "Hidden", if self.shows_hidden { 1 } else { 2 });
        write(self.is_compact != before.is_compact, "UseCompactMode", self.is_compact as u32);
        write(self.has_check_boxes != before.has_check_boxes, "AutoCheckSelect", self.has_check_boxes as u32);
        write(self.starts_in_this_pc != before.starts_in_this_pc, "LaunchTo", if self.starts_in_this_pc { 1 } else { 2 });
        if self.has_old_menu != before.has_old_menu {
            if self.has_old_menu {
                system::write(&format!(r"{}\InprocServer32", menu()), "", Value::Text(String::new()));
            } else {
                system::remove_all(&menu());
            }
        }
        if self != before && !cfg!(feature = "film") {
            tell_explorer();
        }
    }
}

/// Lets every open folder read those settings again.
fn tell_explorer() {
    unsafe extern "system" fn refresh(window: HWND, _: LPARAM) -> BOOL {
        const REFRESH: usize = 0xA220;
        let mut class = [0u16; 32];
        let length = unsafe { GetClassNameW(window, &mut class) } as usize;
        if class[..length].iter().copied().eq("CabinetWClass".encode_utf16()) {
            let _ = unsafe { PostMessageW(Some(window), WM_COMMAND, WPARAM(REFRESH), LPARAM(0)) };
        }
        true.into()
    }
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
        let what = w!("ShellState");
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(what.as_ptr() as isize), SMTO_ABORTIFHUNG, 200, None);
        let _ = EnumWindows(Some(refresh), LPARAM(0));
    }
}
