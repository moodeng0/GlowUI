//! Every module in a program has a list with the addresses of the Windows functions it uses. This swaps some of
//! those addresses for ours, so we hear about it when Explorer paints something, and puts them back again.
//! No code of Windows is changed.

use crate::windows::*;
use core::ffi::{CStr, c_void};
use std::{
    collections::HashSet,
    ops::Range,
    sync::{Mutex, atomic::{AtomicPtr, Ordering::SeqCst}},
};
use windows_core::*;

pub type Address = *mut c_void;

/// One function of Windows, and what should be called instead.
pub struct Swap {
    /// The file it's in. Other modules may know it by another name, so this only matters for the number.
    pub library: PCWSTR,
    pub name: &'static CStr,
    /// Some modules ask for it by number instead of by name.
    pub number: Option<u16>,
    pub ours: Address,
    /// Where to keep the address of the real one
    pub real: &'static AtomicPtr<c_void>,
}
unsafe impl Sync for Swap {}

struct Swapped {
    place: usize,
    before: usize,
    ours: usize,
}

static SWAPPED: Mutex<Vec<Swapped>> = Mutex::new(Vec::new());

/// Swaps functions in the modules with these names. Modules that were done already are left alone, so this can run
/// again when there may be new ones.
pub fn swap(modules: &[&str], swaps: &[Swap]) {
    let mut done = super::lock(&SWAPPED);
    let known: HashSet<usize> = done.iter().map(|s| s.place).collect();
    for swap in swaps {
        if swap.real.load(SeqCst).is_null() {
            let real = unsafe { GetProcAddress(GetModuleHandleW(swap.library), PCSTR(swap.name.as_ptr() as _)) };
            swap.real.store(real.map_or(core::ptr::null_mut(), |f| f as Address), SeqCst);
        }
    }
    for (module, name) in loaded() {
        if !modules.contains(&name.as_str()) {
            continue;
        }
        let imports = unsafe { imports_of(module) };
        for swap in swaps.iter().filter(|s| !s.real.load(SeqCst).is_null()) {
            for import in imports.iter().filter(|i| i.is(swap) && !known.contains(&(i.place as usize))) {
                if let Some(before) = write(import.place, swap.ours) {
                    done.push(Swapped { place: import.place as usize, before: before as usize, ours: swap.ours as usize });
                }
            }
        }
    }
}

/// Puts every address back, except where some other program changed it after us.
pub fn undo() {
    for swapped in super::lock(&SWAPPED).drain(..) {
        let place = swapped.place as *mut Address;
        if unsafe { place.read_volatile() } as usize == swapped.ours {
            write(place, swapped.before as Address);
        }
    }
}

struct Import {
    library: &'static CStr,
    name: Option<&'static CStr>,
    number: u16,
    place: *mut Address,
}

impl Import {
    fn is(&self, swap: &Swap) -> bool {
        match self.name {
            Some(name) => name == swap.name,
            // A number only means something together with the file.
            None => swap.number == Some(self.number) && {
                let mine = unsafe { swap.library.to_string() }.unwrap_or_default();
                self.library.to_string_lossy().eq_ignore_ascii_case(&mine)
            },
        }
    }
}

unsafe fn at<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { (base.add(offset) as *const T).read_unaligned() }
}

/// Reads the two lists of a module: what Windows looked up when it was loaded, and what's looked up on first use.
unsafe fn imports_of(module: HMODULE) -> Vec<Import> {
    const HEADER: usize = 0x3C;
    const DIRECTORIES: usize = 24 + 112;
    let base = module as *const u8;
    let mut found = Vec::new();
    unsafe {
        let header = at::<u32>(base, HEADER) as usize;
        let directory = |i: usize| at::<u32>(base, header + DIRECTORIES + i * 8) as usize;
        let mut read = |library: usize, names: usize, places: usize| {
            for i in 0.. {
                let entry: u64 = at(base, names + i * 8);
                if entry == 0 {
                    break;
                }
                let is_number = entry >> 63 != 0;
                found.push(Import {
                    library: CStr::from_ptr(base.add(library) as _),
                    name: (!is_number).then(|| CStr::from_ptr(base.add(entry as u32 as usize + 2) as _)),
                    number: entry as u16,
                    place: base.add(places + i * 8) as *mut Address,
                });
            }
        };
        // (which list, the size of one line, and where in it the library, names and places are)
        for (list, size, library, names, places) in [(1, 20, 12, 0, 16), (13, 32, 4, 16, 12)] {
            let mut line = directory(list);
            while line != 0 {
                let part = |offset| at::<u32>(base, line + offset) as usize;
                if part(library) == 0 || part(places) == 0 {
                    break;
                }
                if part(names) != 0 {
                    read(part(library), part(names), part(places));
                }
                line += size;
            }
        }
    }
    found
}

/// Returns what was there before.
pub fn write(place: *mut Address, value: Address) -> Option<Address> {
    const READ_WRITE: u32 = 4;
    unsafe {
        let mut before = 0;
        if !VirtualProtect(place as _, size_of::<Address>(), READ_WRITE, &mut before).as_bool() {
            return None;
        }
        let old = (*(place as *const AtomicPtr<c_void>)).swap(value, SeqCst);
        let _ = VirtualProtect(place as _, size_of::<Address>(), before, &mut before);
        Some(old)
    }
}

/// Where one part of a module is in memory, such as ".text" for its code.
pub fn section(module: HMODULE, name: &str) -> Option<Range<usize>> {
    const HEADER: usize = 0x3C;
    const LINE: usize = 40;
    let base = module as *const u8;
    unsafe {
        let header = at::<u32>(base, HEADER) as usize;
        let first = header + 24 + at::<u16>(base, header + 20) as usize;
        let count = at::<u16>(base, header + 6) as usize;
        (0..count).map(|i| first + i * LINE).find_map(|line| {
            let mut wanted = [0u8; 8];
            wanted[..name.len()].copy_from_slice(name.as_bytes());
            let start = base as usize + at::<u32>(base, line + 12) as usize;
            (at::<[u8; 8]>(base, line) == wanted).then(|| start..start + at::<u32>(base, line + 8) as usize)
        })
    }
}

/// Every module in this program, with its name in small letters.
fn loaded() -> Vec<(HMODULE, String)> {
    unsafe {
        let mut list = vec![core::ptr::null_mut(); 2048];
        let mut size = 0;
        if !K32EnumProcessModules(GetCurrentProcess(), list.as_mut_ptr(), size_of_val(&list[..]) as u32, &mut size).as_bool() {
            return Vec::new();
        }
        list.truncate(size as usize / size_of::<HMODULE>());
        let name = |module| {
            let mut path = [0u16; 512];
            let length = GetModuleFileNameW(module, PWSTR(path.as_mut_ptr()), path.len() as u32);
            String::from_utf16_lossy(&path[..length as usize]).rsplit('\\').next().unwrap_or_default().to_lowercase()
        };
        list.into_iter().map(|module| (module, name(module))).collect()
    }
}
