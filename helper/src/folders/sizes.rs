//! Shows the size of folders in the Size column. Explorer leaves that empty, because counting takes a while. So this
//! counts in the background, and tells Explorer to ask again as soon as it knows.
//!
//! Inside Windows there's a table that says which function gives the value for which column. The line for the size is
//! pointed to a function of ours, and back again afterwards. Sorting by size works the same way.

use super::{class, dark::is_folder, imports, lock, thread_of, windows_in};
use crate::{log, safely, windows::*};
use core::ffi::c_void;
use std::{
    cell::Cell,
    cmp::Ordering,
    collections::HashMap,
    fs,
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    sync::{
        Condvar, Mutex,
        atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering::{Relaxed, SeqCst}},
    },
    thread,
    time::{Duration, Instant},
};
use windows_core::*;

type GetSize = unsafe extern "system" fn(*mut c_void, *const ITEMIDLIST, *const c_void, *mut Value) -> HRESULT;

/// How Windows hands over a value of any kind
#[repr(C)]
struct Value {
    kind: u16,
    unused: [u16; 3],
    number: u64,
    more: u64,
}
const EMPTY: u16 = 0;
const WHOLE_NUMBER: u16 = 21;

static ON: AtomicBool = AtomicBool::new(false);
static REAL: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
/// Where in the table the function is, once it has been found
static PLACE: Mutex<Option<usize>> = Mutex::new(None);

pub fn set(on: bool) -> Result<()> {
    if ON.swap(on, SeqCst) == on {
        return Ok(());
    }
    let mut place = lock(&PLACE);
    if on {
        if place.is_none() {
            *place = unsafe { find() };
            log!("folder sizes: the table is {}", if place.is_some() { "found" } else { "not there" });
        }
        let Some(place) = *place else { return Ok(()) };
        let place = place as *mut imports::Address;
        // Someone may ask right after the swap, so the real one has to be known before.
        REAL.store(unsafe { place.read_volatile() }, SeqCst);
        imports::write(place, get_size as *mut c_void).ok_or_else(Error::empty)?;
    } else if let Some(place) = *place {
        let place = place as *mut imports::Address;
        if unsafe { place.read_volatile() } == get_size as *mut c_void {
            imports::write(place, REAL.load(SeqCst));
        }
        undo_sorting();
        lock(&WAITING).clear();
        lock(&KNOWN).get_or_insert_default().clear();
    }
    refresh_open_folders(|_| true);
    Ok(())
}

// ---- The table ----

#[repr(C)]
#[derive(PartialEq)]
struct Column {
    family: GUID,
    number: u32,
}

/// The column "Size", and "Date modified" that comes shortly after it in the same table
const SIZE: Column = Column { family: GUID::from_u128(0xB725F130_47EF_101A_A5F1_02608C9EEBAC), number: 12 };
const MODIFIED: Column = Column { number: 14, ..SIZE };

/// Looks for a line that has the column "Size", a zero and the address of some code, with "Date modified" a few lines
/// further. Every version of Windows has it in a different place. If it isn't exactly like that, nothing is changed.
unsafe fn find() -> Option<usize> {
    const LINE: usize = 24;
    let library = unsafe { GetModuleHandleW(w!("windows.storage.dll")) };
    if library.is_null() {
        return None;
    }
    let (text, data) = (imports::section(library, ".text")?, imports::section(library, ".rdata")?);
    let read = |place: usize| unsafe { (place as *const usize).read() };
    let is_about = |place: usize, column: &Column| {
        let fits = place >= data.start && place + size_of::<Column>() <= data.end && place % 4 == 0;
        fits && unsafe { &*(place as *const Column) } == column
    };
    let is_line = |line: usize, column: &Column| {
        line + LINE <= data.end && is_about(read(line), column) && read(line + 8) == 0 && text.contains(&read(line + 16))
    };
    let mut found = data.clone().step_by(8).filter(|&line| is_line(line, &SIZE) && (1..10).any(|i| is_line(line + i * LINE, &MODIFIED)));
    let line = found.next()?;
    // Two of them would mean that we don't know which one it is.
    found.next().is_none().then_some(line + 16)
}

// ---- Answering Explorer ----

unsafe extern "system" fn get_size(folder: *mut c_void, item: *const ITEMIDLIST, about: *const c_void, value: *mut Value) -> HRESULT {
    unsafe {
        let real: GetSize = core::mem::transmute(REAL.load(Relaxed));
        let result = real(folder, item, about, value);
        // Files have a size already.
        if result == HRESULT(0) && !value.is_null() && (*value).kind == EMPTY && ON.load(Relaxed) {
            if let Some(Some(size)) = safely("a folder size", || Ok(if is_for_a_window() { size_of_item(folder, item) } else { None })) {
                (*value).number = size;
                (*value).kind = WHOLE_NUMBER;
            }
        }
        result
    }
}

/// Copying and deleting ask for sizes too, on threads of their own. They add up all files themselves, so with the size
/// of the folder on top they'd count everything twice.
fn is_for_a_window() -> bool {
    /// Looking through all windows takes a while, and big folders ask thousands of times.
    const STAYS_TRUE: Duration = Duration::from_millis(200);
    thread_local!(static HAS_WINDOW: Cell<Option<(bool, Instant)>> = const { Cell::new(None) });
    match HAS_WINDOW.get() {
        Some((has, since)) if has || since.elapsed() < STAYS_TRUE => has,
        _ => {
            let thread = unsafe { GetCurrentThreadId() };
            let found = windows_in(None).into_iter().any(|w| thread_of(w) == thread && is_folder(w));
            HAS_WINDOW.set(Some((found, Instant::now())));
            found
        }
    }
}

unsafe fn size_of_item(folder: *mut c_void, item: *const ITEMIDLIST) -> Option<u64> {
    let folder: IShellFolder2 = unsafe { IUnknown::from_raw_borrowed(&folder) }?.cast().ok()?;
    follow_sorting(&folder);
    ask(unsafe { path_of(&folder, item) }?, true)
}

unsafe fn path_of(folder: &IShellFolder2, item: *const ITEMIDLIST) -> Option<String> {
    const FOR_PARSING: u32 = 0x8000;
    let path = unsafe {
        let mut name = STRRET::default();
        folder.GetDisplayNameOf(Some(item), FOR_PARSING, &mut name).ok().ok()?;
        let mut text = [0u16; 1024];
        StrRetToBufW(&mut name, item, PWSTR(text.as_mut_ptr()), text.len() as u32).ok().ok()?;
        PCWSTR(text.as_ptr()).to_string().ok()?
    };
    Some(path)
}

// ---- Sorting ----

type Compare = unsafe extern "system" fn(*mut c_void, isize, *const ITEMIDLIST, *const ITEMIDLIST) -> HRESULT;

/// Every kind of folder has a table with its functions. These are the lines that say how to compare two items.
struct Comparer {
    place: usize,
    real: usize,
}
static COMPARERS: Mutex<Vec<Comparer>> = Mutex::new(Vec::new());

/// Where "CompareIDs" is in such a table
const COMPARE: usize = 7;

fn place_of_compare(folder: *mut c_void) -> usize {
    unsafe { *(folder as *const usize) + COMPARE * size_of::<usize>() }
}

/// Windows that were sorted before every size was known. They're sorted again as soon as it's all counted.
static TOO_EARLY: Mutex<Vec<u32>> = Mutex::new(Vec::new());
const ALL_WINDOWS: u32 = 0;

/// Makes sure that this kind of folder asks us how to sort.
fn follow_sorting(folder: &IShellFolder2) {
    let place = place_of_compare(folder.as_raw());
    let address = place as *mut imports::Address;
    if unsafe { address.read_volatile() } == compare as *mut c_void {
        return;
    }
    let mut comparers = lock(&COMPARERS);
    let library = unsafe { GetModuleHandleW(w!("windows.storage.dll")) };
    let is_in = |part: &str, what: usize| imports::section(library, part).is_some_and(|p| p.contains(&what));
    // It may have been turned off since.
    if !ON.load(SeqCst) || !is_in(".rdata", place) {
        return;
    }
    let real = unsafe { address.read_volatile() } as usize;
    if !is_in(".text", real) {
        return;
    }
    // Known before the swap, because someone may ask right after it. They stay in the list for the same reason.
    if !comparers.iter().any(|c| c.place == place) {
        comparers.push(Comparer { place, real });
    }
    drop(comparers);
    imports::write(address, compare as *mut c_void);
    // Everything that's open now was sorted without us.
    lock(&TOO_EARLY).push(ALL_WINDOWS);
    if !ON.load(SeqCst) {
        undo_sorting();
    }
}

fn undo_sorting() {
    for comparer in lock(&COMPARERS).iter() {
        let place = comparer.place as *mut imports::Address;
        if unsafe { place.read_volatile() } == compare as *mut c_void {
            imports::write(place, comparer.real as _);
        }
    }
}

unsafe extern "system" fn compare(folder: *mut c_void, how: isize, a: *const ITEMIDLIST, b: *const ITEMIDLIST) -> HRESULT {
    let place = place_of_compare(folder);
    let Some(real) = lock(&COMPARERS).iter().find(|c| c.place == place).map(|c| c.real) else { return HRESULT(0) };
    if ON.load(Relaxed) {
        let order = safely("sorting by size", || Ok(unsafe { compare_folders(folder, how, a, b) })).flatten();
        match order {
            Some(Ordering::Less) => return HRESULT(0xFFFF),
            Some(Ordering::Greater) => return HRESULT(1),
            _ => (),
        }
    }
    unsafe {
        let real: Compare = core::mem::transmute(real);
        real(folder, how, a, b)
    }
}

/// Which of two folders is bigger, if that's the question. For everything else Windows knows the answer.
unsafe fn compare_folders(folder: *mut c_void, how: isize, a: *const ITEMIDLIST, b: *const ITEMIDLIST) -> Option<Ordering> {
    const COLUMN: isize = 0xFFFF;
    unsafe {
        let folder: &IShellFolder2 = IShellFolder2::from_raw_borrowed(&folder)?;
        let mut column = PROPERTYKEY::default();
        // The first column is the name, which is asked for most.
        if how & COLUMN == 0 || a.is_null() || b.is_null() || folder.MapColumnToSCID((how & COLUMN) as u32, &mut column).is_err() {
            return None;
        }
        if (column.fmtid, column.pid) != (SIZE.family, SIZE.number) || !is_plain_folder(folder, a) || !is_plain_folder(folder, b) {
            return None;
        }
        // One that isn't counted yet goes with the empty ones, until everything is counted.
        let size = |item| path_of(folder, item).and_then(|path| ask(path, false)).unwrap_or(0);
        Some(size(a).cmp(&size(b)))
    }
}

/// A folder on a drive. Zip files say that they're folders too, but those have a size of their own.
unsafe fn is_plain_folder(folder: &IShellFolder2, item: *const ITEMIDLIST) -> bool {
    const FOLDER: u32 = 0x2000_0000;
    const STREAM: u32 = 0x0040_0000;
    unsafe {
        // Only things that are directly in this folder
        let length = (item as *const u16).read_unaligned() as usize;
        if length == 0 || ((item as *const u8).add(length) as *const u16).read_unaligned() != 0 {
            return false;
        }
        let mut about = FOLDER | STREAM;
        folder.GetAttributesOf(1, Some(&mut { item }), &mut about).is_ok() && about & (FOLDER | STREAM) == FOLDER
    }
}

// ---- Counting ----

#[derive(Default)]
struct Known {
    /// Nothing if it hasn't been counted yet, or if that isn't allowed
    size: Option<u64>,
    since: Option<Instant>,
    is_waiting: bool,
}

/// What has been counted so far
static KNOWN: Mutex<Option<HashMap<String, Known>>> = Mutex::new(None);
/// What still has to be counted. The last one goes first, because that's the folder someone is looking at now.
static WAITING: Mutex<Vec<String>> = Mutex::new(Vec::new());
static MORE: Condvar = Condvar::new();
static COUNTERS: AtomicU32 = AtomicU32::new(0);

/// After this long a size is counted again when someone looks at it
const STAYS_FRESH: Duration = Duration::from_secs(20);

/// The size if it's known. Otherwise it's counted, and Explorer hears about it later. Folders that someone sees go
/// before those that only have to be sorted.
fn ask(path: String, is_seen: bool) -> Option<u64> {
    if !is_countable(&path) {
        return None;
    }
    let mut known = lock(&KNOWN);
    let about = known.get_or_insert_default().entry(path.clone()).or_default();
    let is_old = about.since.is_none_or(|s| is_seen && s.elapsed() >= STAYS_FRESH);
    let (size, was_waiting) = (about.size, about.is_waiting);
    about.is_waiting |= is_old;
    if !is_seen && about.since.is_none() {
        let (mut early, thread) = (lock(&TOO_EARLY), unsafe { GetCurrentThreadId() });
        if !early.contains(&thread) {
            early.push(thread);
            // Explorer sorts big folders in the background. Then there's no telling which window it's for.
            if !is_for_a_window() {
                early.push(ALL_WINDOWS);
            }
        }
    }
    drop(known);
    if is_old && (is_seen || !was_waiting) {
        let mut waiting = lock(&WAITING);
        if was_waiting {
            waiting.retain(|p| *p != path);
        }
        if is_seen {
            waiting.push(path);
        } else {
            waiting.insert(0, path);
        }
        MORE.notify_one();
        drop(waiting);
        start_counters();
    }
    size
}

/// Only folders on drives of this PC. Counting on another PC could take forever.
fn is_countable(path: &str) -> bool {
    const REMOVABLE: u32 = 2;
    const FIXED: u32 = 3;
    let Some(drive) = path.get(..3).filter(|d| d.ends_with(":\\")) else { return false };
    let drive = HSTRING::from(drive);
    matches!(unsafe { GetDriveTypeW(PCWSTR(drive.as_ptr())) }, REMOVABLE | FIXED)
}

fn start_counters() {
    const MOST: u32 = 2;
    while COUNTERS.load(SeqCst) < MOST {
        COUNTERS.fetch_add(1, SeqCst);
        thread::spawn(|| {
            safely("counting", || {
                count_all();
                Ok(())
            });
            COUNTERS.fetch_sub(1, SeqCst);
        });
    }
}

fn count_all() {
    const IDLE: Duration = Duration::from_secs(30);
    const IN_BACKGROUND: i32 = 0x10000;
    unsafe { _ = SetThreadPriority(GetCurrentThread(), IN_BACKGROUND) };
    loop {
        let path = {
            let waiting = lock(&WAITING);
            let (mut waiting, _) = MORE.wait_timeout_while(waiting, IDLE, |w| w.is_empty()).unwrap_or_else(|e| e.into_inner());
            match waiting.pop() {
                Some(path) => path,
                None => return,
            }
        };
        let size = count(Path::new(&path));
        if !ON.load(SeqCst) {
            continue;
        }
        let now = Known { size, since: Some(Instant::now()), is_waiting: false };
        let before = lock(&KNOWN).get_or_insert_default().insert(path.clone(), now);
        if before.and_then(|b| b.size) != size {
            refresh(&path);
        }
        if lock(&WAITING).is_empty() {
            let early = core::mem::take(&mut *lock(&TOO_EARLY));
            refresh_open_folders(|thread| early.contains(&thread) || early.contains(&ALL_WINDOWS));
        }
    }
}

/// Adds up all files in a folder. Returns nothing if it isn't allowed to look inside, or if it isn't needed anymore.
fn count(folder: &Path) -> Option<u64> {
    const COMES_FROM_THE_CLOUD: u32 = 0x40000;
    // Without this, very long paths don't work.
    let mut folders = vec![PathBuf::from(format!(r"\\?\{}", folder.display()))];
    // A link leads to files that are somewhere else.
    if fs::symlink_metadata(&folders[0]).ok()?.file_type().is_symlink() {
        return None;
    }
    let mut size = 0;
    let mut is_first = true;
    while let Some(folder) = folders.pop() {
        if !ON.load(Relaxed) {
            return None;
        }
        let Ok(items) = fs::read_dir(&folder) else {
            if is_first {
                return None;
            }
            continue;
        };
        is_first = false;
        for item in items.flatten() {
            let (Ok(kind), Ok(about)) = (item.file_type(), item.metadata()) else { continue };
            if kind.is_dir() {
                // Looking inside would download the list first.
                if about.file_attributes() & COMES_FROM_THE_CLOUD == 0 {
                    folders.push(item.path());
                }
            } else if !kind.is_symlink() {
                size += about.len();
            }
        }
    }
    Some(size)
}

/// Lets Explorer ask for everything about one folder again.
fn refresh(path: &str) {
    const ITEM_CHANGED: i32 = 0x2000;
    const BY_PATH: u32 = 5;
    let path: Vec<u16> = Path::new(path).as_os_str().encode_wide().chain([0]).collect();
    unsafe { SHChangeNotify(ITEM_CHANGED, BY_PATH, path.as_ptr() as _, core::ptr::null()) };
}

/// Lets open folders ask for everything again. Every window has a thread of its own.
fn refresh_open_folders(is_wanted: impl Fn(u32) -> bool) {
    const COMMAND: u32 = 0x111;
    const REFRESH: usize = 0x7103;
    for folder in windows_in(None).into_iter().filter(|&w| is_folder(w) && is_wanted(thread_of(w))) {
        for view in windows_in(Some(folder)).into_iter().filter(|&w| class(w) == "SHELLDLL_DefView") {
            unsafe { _ = PostMessageW(view, COMMAND, REFRESH, 0) };
        }
    }
}
