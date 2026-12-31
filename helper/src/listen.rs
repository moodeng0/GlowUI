//! Waits for GlowUI to ask for something, and does it.

use crate::{entry::{self, Site}, log, music, notes::{self, Look, Notes, Song}, safely, search::{self, Search}, windows::*};
use std::{
    sync::{Mutex, atomic::{AtomicBool, Ordering::{Relaxed, SeqCst}}},
    thread::{self, sleep},
    time::{Duration, Instant},
};
use windows_core::*;

const READ_WRITE: u32 = 4;
const READ_AND_WRITE_VIEW: u32 = 6;
pub const FOREVER: u32 = u32::MAX;

static STARTED: AtomicBool = AtomicBool::new(false);
/// The answer when we ask for a way in again
static SITE: Mutex<Option<Site>> = Mutex::new(None);

/// Listening happens on another thread, because Windows waits until this returns.
pub fn start(site: Site) {
    *SITE.lock().unwrap_or_else(|e| e.into_inner()) = Some(site);
    if !STARTED.swap(true, SeqCst) {
        thread::spawn(|| safely("helper stopped", listen));
    }
}

/// Starts looking for taskbars or panels. The way in closes again when the search is dropped.
fn look_around() -> Result<Search> {
    let answer = || SITE.lock().unwrap_or_else(|e| e.into_inner()).take();
    let mut site = answer();
    if site.is_none() && entry::ask(w!("Windows.UI.Xaml.dll"), "VisualDiagConnection", notes::HELPER_ID) {
        let clock = Instant::now();
        while site.is_none() && clock.elapsed() < Duration::from_secs(2) {
            sleep(Duration::from_millis(5));
            site = answer();
        }
    }
    Search::start(&site.ok_or_else(Error::empty)?)
}

/// The line to GlowUI. There can be two in one program: one for the taskbar and one for File Explorer's windows.
pub struct Line<T: 'static> {
    pub notes: &'static T,
    pub asked: HANDLE,
    pub answered: HANDLE,
    pub here: HANDLE,
}

/// `T` is made of numbers that can be used from any program at any time, and starts out as all zeros.
pub fn open<T>(whose: &str) -> Option<Line<T>> {
    unsafe {
        let name = |what| HSTRING::from(notes::name(GetCurrentProcessId(), &format!("{whose}{what}")));
        let (file, asked, answered, here) = (name("Notes"), name("Asked"), name("Answered"), name("Here"));
        let none = core::ptr::null_mut();
        let memory = CreateFileMappingW(-1_isize as HANDLE, none, READ_WRITE, 0, size_of::<T>() as u32, PCWSTR(file.as_ptr()));
        let view = MapViewOfFile(memory, READ_AND_WRITE_VIEW, 0, 0, size_of::<T>());
        let line = Line {
            notes: (view as *const T).as_ref()?,
            asked: CreateEventW(none, false.into(), false.into(), PCWSTR(asked.as_ptr())),
            answered: CreateEventW(none, false.into(), false.into(), PCWSTR(answered.as_ptr())),
            here: CreateMutexW(none, false.into(), PCWSTR(here.as_ptr())),
        };
        (!line.asked.is_null() && !line.answered.is_null() && !line.here.is_null()).then_some(line)
    }
}

fn listen() -> Result<()> {
    let Some(Line::<Notes> { notes, asked, answered, here }) = open(notes::TASKBAR) else { return Ok(()) };
    let _apartment = init_mta();
    log::KEEP.store(notes.keep_log.load(SeqCst) != 0, Relaxed);
    // Staying connected can upset Explorer in some Windows versions, so there we look once and stop.
    // The panels of the pop-ups are new every time they open, so there we keep watching while GlowUI needs it.
    // The Settings app has a single one, but makes hundreds of pieces for every page (see `Site`).
    // GlowUI asked before it started us. So the first panel can look right as soon as it's found.
    search::expect(Look::read(notes));
    let mut watching = Some(look_around()?);
    let mut looked = notes.look_again.load(SeqCst);
    notes.version.store(notes::VERSION, SeqCst);

    loop {
        let request = notes.asked.load(SeqCst);
        log::KEEP.store(notes.keep_log.load(SeqCst) != 0, Relaxed);
        let look = Look::read(notes);
        if look.music != 0
            && let Some(song) = Song::read(notes)
        {
            *music::SONG.lock().unwrap_or_else(|e| e.into_inner()) = song;
            music::TELL.store(notes.music_window.load(SeqCst), SeqCst);
        }
        let again = notes.look_again.load(SeqCst);
        if watching.is_none() && (again != looked || !*search::IS_EXPLORER && !look.is_normal()) {
            watching = safely("looking again", look_around);
        }
        looked = again;
        if let Some(search) = &watching {
            search.wait();
        }
        if *search::IS_EXPLORER || look.is_normal() || search::has_settings() {
            watching = None;
        }
        notes.found.store(search::draw(look), SeqCst);
        notes.answered.store(request, SeqCst);
        unsafe { _ = SetEvent(answered) };

        // Nothing is different, so there's nothing to undo when GlowUI closes.
        let waits = [asked, here];
        let count = if look.is_normal() { 1 } else { 2 };
        if unsafe { WaitForMultipleObjects(count, waits.as_ptr(), false.into(), FOREVER) } != 0 {
            unsafe { _ = ReleaseMutex(here) };
            log!("GlowUI has closed");
            Look::default().write(notes);
        }
    }
}
