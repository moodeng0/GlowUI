//! How Windows starts the helper.

use crate::{folders, listen, notes, windows::*};
use core::ffi::c_void;
use std::thread;
use windows_core::*;

const CLASS_NOT_AVAILABLE: HRESULT = HRESULT(0x80040111_u32 as i32);
const NO_AGGREGATION: HRESULT = HRESULT(0x80040110_u32 as i32);
const FAIL: HRESULT = HRESULT(0x80004005_u32 as i32);
const NOT_THERE: HRESULT = HRESULT(0x80070490_u32 as i32);
const OK: HRESULT = HRESULT(0);
const FALSE: HRESULT = HRESULT(1);

/// Windows' way in. It may be used from any thread.
///
/// As long as anyone has this, Windows writes something down about every piece any window in the program makes, and
/// never throws it away. So let go of it as soon as possible, or Explorer needs more and more memory.
#[derive(Clone)]
pub struct Site(pub IUnknown);
unsafe impl Send for Site {}

/// Asks for a way in from here, when GlowUI isn't the one asking. The answer goes to `SetSite`.
pub fn ask(library: PCWSTR, end: &str, id: u128) -> bool {
    type Start = unsafe extern "system" fn(PCWSTR, u32, PCWSTR, PCWSTR, GUID, PCWSTR) -> HRESULT;
    const MOST: u32 = 200;
    const MOST_PROBLEMS: u32 = 8;
    let Some(start) = (unsafe { GetProcAddress(GetModuleHandleW(library), s!("InitializeXamlDiagnosticsEx")) }) else { return false };
    let mut path = [0u16; 512];
    unsafe { GetModuleFileNameW(folders::me(), PWSTR(path.as_mut_ptr()), path.len() as u32) };
    let mut problems = 0;
    for number in 1..=MOST {
        let name = HSTRING::from(format!("{end}{number}"));
        // Every thread gets one try.
        let result = thread::spawn(move || unsafe {
            let start: Start = core::mem::transmute(start);
            start(PCWSTR(name.as_ptr()), GetCurrentProcessId(), PCWSTR::null(), PCWSTR(path.as_ptr()), GUID::from_u128(id), PCWSTR::null())
        });
        let result = result.join().unwrap_or(FAIL);
        if result.is_ok() {
            crate::log!("connected as {end}{number}");
            return true;
        }
        problems += (result != NOT_THERE) as u32;
        if problems == MOST_PROBLEMS {
            break;
        }
    }
    false
}

#[implement(IObjectWithSite, Agile = false)]
struct Entry {
    is_for_folders: bool,
}

impl IObjectWithSite_Impl for Entry_Impl {
    fn SetSite(&self, site: Ref<IUnknown>) -> HRESULT {
        if let Some(site) = site.cloned().map(Site) {
            if self.is_for_folders { folders::connected(site) } else { listen::start(site) }
        }
        OK
    }

    fn GetSite(&self, _: *const GUID, _: *mut *mut c_void) -> Result<()> {
        Err(FAIL.into()) // see `Site`
    }
}

#[implement(IClassFactory, Agile = false)]
struct Factory {
    is_for_folders: bool,
}

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, id: *const GUID, result: *mut *mut c_void) -> Result<()> {
        if outer.is_some() {
            return Err(NO_AGGREGATION.into());
        }
        let entry: IUnknown = Entry { is_for_folders: self.is_for_folders }.into();
        unsafe { entry.query(id, result).ok() }
    }

    fn LockServer(&self, _lock: BOOL) -> HRESULT {
        OK
    }
}

#[unsafe(no_mangle)]
extern "system" fn DllGetClassObject(wanted: *const GUID, id: *const GUID, result: *mut *mut c_void) -> HRESULT {
    unsafe {
        let is_for_folders = *wanted == GUID::from_u128(notes::TOP_BAR_ID);
        if !is_for_folders && *wanted != GUID::from_u128(notes::HELPER_ID) {
            return CLASS_NOT_AVAILABLE;
        }
        let factory: IUnknown = Factory { is_for_folders }.into();
        factory.query(id, result)
    }
}

/// The other way in, for the windows of File Explorer. GlowUI asks Windows to call this once in Explorer, which loads
/// the helper there. After that GlowUI lets go of it again.
#[unsafe(no_mangle)]
extern "system" fn Hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    folders::start();
    unsafe { CallNextHookEx(core::ptr::null_mut(), code, w, l) }
}

/// Never unload: our thread is always listening.
#[unsafe(no_mangle)]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    FALSE
}

/// Lets a test loader start one version after another without using up Explorer's connections.
#[cfg(feature = "dev")]
#[unsafe(no_mangle)]
extern "C" fn Run(site: *mut c_void) -> i32 {
    if let Some(site) = unsafe { IUnknown::from_raw_borrowed(&site) } {
        listen::start(Site(site.clone()));
    }
    0
}
