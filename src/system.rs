//! Small things Windows does for us: settings in the registry, the clipboard, folders.

use std::path::PathBuf;
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE, HGLOBAL, LPARAM, RECT},
        Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
        System::{Com::CoTaskMemFree, DataExchange::*, Memory::*, Registry::*, Threading::*},
        UI::Shell::{FOLDERID_Desktop, FOLDERID_LocalAppData, FOLDERID_ProgramFiles, FOLDERID_Programs, FOLDERID_RoamingAppData, FOLDERID_System, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
    },
    core::*,
};

// ---- Folders ----

#[derive(Clone, Copy)]
pub enum Folder {
    /// Settings that belong to the person
    Roaming,
    /// Files that belong to this PC
    Local,
    StartMenu,
    Desktop,
    /// Only an administrator can change what's in there.
    ProgramFiles,
    /// Windows' own programs
    System,
}

pub fn folder(which: Folder) -> PathBuf {
    // Test copies keep everything in a folder of their own.
    #[cfg(feature = "film")]
    if let Some(folder) = std::env::var_os("GLOWUI_TEST_FOLDER")
        && let Some(name) = ["Roaming", "Local", "Start menu", "Desktop", "Program files"].get(which as usize)
    {
        let folder = PathBuf::from(folder).join(name);
        let _ = std::fs::create_dir_all(&folder);
        return folder;
    }
    let id = match which {
        Folder::Roaming => FOLDERID_RoamingAppData,
        Folder::Local => FOLDERID_LocalAppData,
        Folder::StartMenu => FOLDERID_Programs,
        Folder::Desktop => FOLDERID_Desktop,
        Folder::ProgramFiles => FOLDERID_ProgramFiles,
        Folder::System => FOLDERID_System,
    };
    unsafe {
        let Ok(path) = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None) else { return PathBuf::new() };
        let text = path.to_string().unwrap_or_default();
        CoTaskMemFree(Some(path.0 as _));
        text.into()
    }
}

/// Windows 11 has a number for every version, such as 22621.
pub fn windows_version() -> u32 {
    match read_from(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber") {
        Some(Value::Text(number)) => number.parse().unwrap_or(0),
        _ => 0,
    }
}

/// For example "explorer.exe".
pub fn program_name(process: u32) -> Option<String> {
    Some(program_path(process)?.rsplit('\\').next()?.to_string())
}

pub fn program_path(process: u32) -> Option<String> {
    unsafe {
        let program = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let (mut path, mut length) = ([0u16; 1024], 1024);
        let got = QueryFullProcessImageNameW(program, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length);
        let _ = CloseHandle(program);
        got.ok()?;
        Some(String::from_utf16_lossy(&path[..length as usize]))
    }
}

/// What a program calls itself, such as "Windows PowerShell". That's what the Task Manager shows too.
pub fn title_of_program(path: &str) -> Option<String> {
    let path = HSTRING::from(path);
    unsafe {
        let size = GetFileVersionInfoSizeW(&path, None);
        let mut info = vec![0u8; size as usize];
        GetFileVersionInfoW(&path, None, size, info.as_mut_ptr() as _).ok()?;
        let find = |what: &str| {
            let (mut found, mut length) = (std::ptr::null_mut(), 0);
            let is_there = VerQueryValueW(info.as_ptr() as _, &HSTRING::from(what), &mut found, &mut length).as_bool() && length > 0;
            is_there.then_some((found, length as usize))
        };
        let (languages, _) = find(r"\VarFileInfo\Translation")?;
        let [language, letters] = *(languages as *const [u16; 2]);
        let (title, length) = find(&format!(r"\StringFileInfo\{language:04x}{letters:04x}\FileDescription"))?;
        let title = String::from_utf16_lossy(std::slice::from_raw_parts(title as *const u16, length));
        let title = title.trim_end_matches('\0').trim();
        (!title.is_empty()).then(|| title.to_string())
    }
}

// ---- The registry, only the part that belongs to this person ----

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(String),
    Number(u32),
}

/// Where Windows keeps its settings for this person
pub const WINDOWS: &str = if cfg!(feature = "film") { r"Software\GlowUITest" } else { r"Software\Microsoft\Windows\CurrentVersion" };

pub fn read(key: &str, name: &str) -> Option<Value> {
    read_from(HKEY_CURRENT_USER, key, name)
}

fn read_from(root: HKEY, key: &str, name: &str) -> Option<Value> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    unsafe {
        let mut kind = REG_VALUE_TYPE::default();
        let mut size = 0;
        if RegGetValueW(root, &key, &name, RRF_RT_REG_SZ | RRF_RT_REG_DWORD, Some(&mut kind), None, Some(&mut size)) != ERROR_SUCCESS {
            return None;
        }
        let mut bytes = vec![0u8; size as usize];
        if RegGetValueW(root, &key, &name, RRF_RT_REG_SZ | RRF_RT_REG_DWORD, Some(&mut kind), Some(bytes.as_mut_ptr() as _), Some(&mut size)) != ERROR_SUCCESS {
            return None;
        }
        if kind == REG_DWORD {
            return Some(Value::Number(u32::from_ne_bytes(bytes.get(..4)?.try_into().ok()?)));
        }
        let wide: Vec<u16> = bytes[..size as usize].as_chunks::<2>().0.iter().map(|b| u16::from_ne_bytes(*b)).collect();
        Some(Value::Text(String::from_utf16_lossy(&wide).trim_end_matches('\0').to_string()))
    }
}

pub fn write(key: &str, name: &str, value: Value) {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let (kind, bytes) = match value {
        Value::Number(n) => (REG_DWORD, n.to_ne_bytes().to_vec()),
        Value::Text(text) => (REG_SZ, text.encode_utf16().chain([0]).flat_map(u16::to_ne_bytes).collect()),
    };
    unsafe {
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, &key, &name, kind.0, Some(bytes.as_ptr() as _), bytes.len() as u32);
    }
}

pub fn remove(key: &str, name: &str) {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &name);
    }
}

pub fn remove_all(key: &str) {
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key));
    }
}

// ---- The time ----

pub mod time {
    use super::*;
    use crate::taskbar::notes::Face;
    use windows::Win32::{Foundation::SYSTEMTIME, Globalization::*, System::SystemInformation::GetLocalTime};

    /// Now. In videos the clock can stand still, with GLOWUI_CLOCK="2026 12 30 10 24 0".
    fn moment() -> SYSTEMTIME {
        #[cfg(feature = "film")]
        if let Ok(text) = std::env::var("GLOWUI_CLOCK") {
            let mut n = text.split(' ').map(|n| n.parse().unwrap_or(0));
            let mut next = || n.next().unwrap_or(0);
            return SYSTEMTIME { wYear: next(), wMonth: next(), wDay: next(), wHour: next(), wMinute: next(), wSecond: next(), ..Default::default() };
        }
        unsafe { GetLocalTime() }
    }

    fn read(options: TIME_FORMAT_FLAGS, format: Option<&str>) -> String {
        let mut text = [0u16; 80];
        let format = format.map(HSTRING::from);
        // Windows wants either your own way to write it, or the options.
        let options = if format.is_some() { TIME_FORMAT_FLAGS(0) } else { options };
        let length = unsafe { GetTimeFormatEx(PCWSTR::null(), options, Some(&moment()), format.as_ref().map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr())), Some(&mut text)) };
        String::from_utf16_lossy(&text[..(length.max(1) - 1) as usize]).trim().to_string()
    }

    /// The time the way Windows is set up to write it. The marker is AM or PM, if you use those.
    pub fn now(seconds: bool, marker: bool) -> String {
        on(&Face::default(), seconds, marker)
    }

    /// The time on a clock that may have its own way to write it
    pub fn on(face: &Face, seconds: bool, marker: bool) -> String {
        let mut options = TIME_FORMAT_FLAGS(0);
        if !seconds {
            options |= TIME_NOSECONDS;
        }
        if !marker {
            options |= TIME_NOTIMEMARKER;
        }
        read(options, face.time(seconds, marker))
    }

    /// Hours, minutes, seconds and the part of a second, for hands that turn.
    pub fn exactly() -> (f32, f32, f32) {
        let now = moment();
        let seconds = now.wSecond as f32 + now.wMilliseconds as f32 / 1000.0;
        let minutes = now.wMinute as f32 + seconds / 60.0;
        (now.wHour as f32 + minutes / 60.0, minutes, seconds)
    }

    /// Hours, minutes and seconds.
    pub fn part(face: &Face, at: usize) -> String {
        on(face, true, false).split(|c: char| !c.is_ascii_digit()).nth(at).unwrap_or_default().to_string()
    }

    /// Year, month and day
    pub fn today() -> (i32, u32, u32) {
        let now = moment();
        (now.wYear as i32, now.wMonth as u32, now.wDay as u32)
    }

    /// 0 is Monday
    pub fn weekday() -> usize {
        let (year, month, day) = today();
        crate::extras::online::weekday(&format!("{year}-{month}-{day}")).unwrap_or(0)
    }

    fn about_you(what: u32) -> String {
        let mut text = [0u16; 32];
        let length = unsafe { GetLocaleInfoEx(PCWSTR::null(), what, Some(&mut text)) };
        String::from_utf16_lossy(&text[..(length.max(1) - 1) as usize])
    }

    /// Monday to Sunday, as short as they get
    pub fn weekdays() -> [String; 7] {
        std::array::from_fn(|i| about_you(LOCALE_SSHORTESTDAYNAME1 + i as u32))
    }

    pub fn week_starts_on_monday() -> bool {
        about_you(LOCALE_IFIRSTDAYOFWEEK) != "6"
    }

    /// The date in the user's language, for example "ddd d MMM". Without a format it's the short one, all numbers.
    pub fn date(format: &str) -> String {
        let (mut text, wide) = ([0u16; 80], HSTRING::from(format));
        let (options, format) = if format.is_empty() { (DATE_SHORTDATE, PCWSTR::null()) } else { (ENUM_DATE_FORMATS_FLAGS(0), PCWSTR(wide.as_ptr())) };
        let length = unsafe { GetDateFormatEx(PCWSTR::null(), options, Some(&moment()), format, Some(&mut text), PCWSTR::null()) };
        String::from_utf16_lossy(&text[..(length.max(1) - 1) as usize])
    }
}

// ---- Screens ----

/// One of your screens, in real pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Monitor {
    pub all: RECT,
    /// Without the taskbar
    pub room: RECT,
    /// 1 is 100%
    pub scale: f32,
    pub is_main: bool,
}

/// All of your screens, the main one first and the others from left to right.
pub fn monitors() -> Vec<Monitor> {
    use windows::Win32::{Graphics::Gdi::*, UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI}};
    #[cfg(feature = "film")]
    if let Ok(count) = std::env::var("GLOWUI_SCREENS") {
        let screen = |i: i32| {
            let all = RECT { left: i * 1920, top: 0, right: (i + 1) * 1920, bottom: 1080 };
            Monitor { all, room: RECT { bottom: 1032, ..all }, scale: 1.0, is_main: i == 0 }
        };
        return (0..count.parse().unwrap_or(1)).map(screen).collect();
    }
    unsafe extern "system" fn found(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        unsafe {
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let (mut dpi, mut same) = (96, 96);
            if GetMonitorInfoW(monitor, &mut info).as_bool() {
                let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
                const MAIN: u32 = 1;
                let is_main = info.dwFlags & MAIN != 0;
                (*(list.0 as *mut Vec<Monitor>)).push(Monitor { all: info.rcMonitor, room: info.rcWork, scale: dpi as f32 / 96.0, is_main });
            }
        }
        true.into()
    }
    let mut list: Vec<Monitor> = Vec::new();
    unsafe { _ = EnumDisplayMonitors(None, None, Some(found), LPARAM(&mut list as *mut _ as isize)) };
    list.sort_by_key(|m| (!m.is_main, m.all.left, m.all.top));
    list
}

// ---- The wallpaper ----

/// The picture on your main screen. The others can have another one.
pub fn wallpaper_of_main_screen() -> Option<PathBuf> {
    use windows::Win32::{System::Com::*, UI::Shell::{DesktopWallpaper, IDesktopWallpaper}};
    unsafe {
        let desktop: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_LOCAL_SERVER).ok()?;
        for i in 0..desktop.GetMonitorDevicePathCount().ok()? {
            let screen = desktop.GetMonitorDevicePathAt(i).ok()?;
            // Screens that aren't connected anymore have no area, and the main one always starts at 0, 0.
            let is_main = desktop.GetMonitorRECT(PCWSTR(screen.0)).is_ok_and(|area| (area.left, area.top) == (0, 0) && area.right > 0);
            let path = if is_main { desktop.GetWallpaper(PCWSTR(screen.0)).ok() } else { None };
            CoTaskMemFree(Some(screen.0 as _));
            if let Some(path) = path {
                let text = path.to_string().unwrap_or_default();
                CoTaskMemFree(Some(path.0 as _));
                return (!text.is_empty()).then(|| text.into());
            }
        }
        None
    }
}

/// Puts a picture on all of your screens.
pub fn set_wallpaper(path: &std::path::Path) {
    if cfg!(feature = "film") {
        return;
    }
    use windows::Win32::{System::Com::*, UI::Shell::{DWPOS_FILL, DesktopWallpaper, IDesktopWallpaper}};
    unsafe {
        let Ok(desktop) = CoCreateInstance::<_, IDesktopWallpaper>(&DesktopWallpaper, None, CLSCTX_LOCAL_SERVER) else { return };
        if desktop.SetWallpaper(PCWSTR::null(), &HSTRING::from(path)).is_ok() {
            let _ = desktop.SetPosition(DWPOS_FILL);
        }
    }
}

// ---- Asking for a file ----

/// Lets you pick one or more pictures.
pub fn ask_for_pictures(owner: windows::Win32::Foundation::HWND, many: bool) -> Vec<PathBuf> {
    use windows::Win32::{System::Com::*, UI::Shell::{Common::COMDLG_FILTERSPEC, *}};
    let ask = || -> Result<Vec<PathBuf>> {
        unsafe {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Pictures"), pszSpec: w!("*.jpg;*.jpeg;*.png;*.bmp;*.gif;*.tif;*.tiff;*.webp;*.heic;*.jfif") }])?;
            if many {
                dialog.SetOptions(dialog.GetOptions()? | FOS_ALLOWMULTISELECT)?;
            }
            dialog.Show(Some(owner))?;
            let chosen = dialog.GetResults()?;
            let mut paths = Vec::new();
            for i in 0..chosen.GetCount()? {
                let path = chosen.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
                paths.extend(path.to_string().ok().map(PathBuf::from));
                CoTaskMemFree(Some(path.0 as _));
            }
            Ok(paths)
        }
    };
    ask().unwrap_or_default()
}

/// Shows Windows' own window for picking a file. Never call this while a window is being drawn.
pub fn ask_for_file(owner: windows::Win32::Foundation::HWND, saves: bool) -> Option<PathBuf> {
    use windows::Win32::{System::Com::*, UI::Shell::{Common::COMDLG_FILTERSPEC, *}};
    unsafe {
        let dialog: IFileDialog = CoCreateInstance(if saves { &FileSaveDialog } else { &FileOpenDialog }, None, CLSCTX_INPROC_SERVER).ok()?;
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("GlowUI backup"), pszSpec: w!("*.glowui") }]).ok()?;
        dialog.SetDefaultExtension(w!("glowui")).ok()?;
        if saves {
            dialog.SetFileName(w!("My look.glowui")).ok()?;
        }
        dialog.Show(Some(owner)).ok()?;
        let path = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as _));
        text.map(PathBuf::from)
    }
}

// ---- The clipboard ----

const TEXT: u32 = 13;

pub fn copy(text: &str) {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        if OpenClipboard(None).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) {
            let place = GlobalLock(memory) as *mut u16;
            if !place.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), place, wide.len());
                let _ = GlobalUnlock(memory);
                let _ = SetClipboardData(TEXT, Some(HANDLE(memory.0)));
            }
        }
        let _ = CloseClipboard();
    }
}

pub fn paste() -> String {
    unsafe {
        if OpenClipboard(None).is_err() {
            return String::new();
        }
        let mut text = String::new();
        if let Ok(data) = GetClipboardData(TEXT) {
            let memory = HGLOBAL(data.0);
            let place = GlobalLock(memory) as *const u16;
            if !place.is_null() {
                let most = GlobalSize(memory) / 2;
                let wide = std::slice::from_raw_parts(place, most);
                let end = wide.iter().position(|&c| c == 0).unwrap_or(most);
                text = String::from_utf16_lossy(&wide[..end]);
                let _ = GlobalUnlock(memory);
            }
        }
        let _ = CloseClipboard();
        text
    }
}
