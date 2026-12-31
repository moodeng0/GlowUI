//! The top of a folder window: the tabs, the address bar and the buttons. That part is much newer than the rest of
//! Explorer and is made like a web page, out of pieces with names. Windows has a way to look at those pieces and change
//! them, made for finding problems in apps. We take the background off a few of them.

use super::{lock, on_thread_of, tasks, thread_of, windows_in};
use crate::{entry::{self, Site}, log, notes, safely, windows::*};
use std::{
    sync::{Mutex, atomic::{AtomicBool, AtomicI32, Ordering::SeqCst}},
    thread::{self, sleep},
    time::{Duration, Instant},
};
use windows_core::*;

/// The pieces with a background we don't want: what kind they are, their name, and what to take off.
const PIECES: [(&str, &str, &str); 9] = [
    ("Grid", "CommandBarControlRootGrid", "Grid.Background"),
    ("Grid", "NavigationBarControlGrid", "Grid.Background"),
    ("Grid", "HomeViewRootGrid", "Grid.Background"),
    ("Grid", "DetailsViewControlRootGrid", "Grid.Background"),
    ("CommandBar", "FileExplorerCommandBar", "CommandBar.Background"),
    ("CommandBar", "FileExplorerSecondaryCommandBar", "CommandBar.Background"),
    ("Path", "SelectedBackgroundPath", "Path.Fill"),
    ("Border", "LeftBottomBorderLine", "Border.BorderBrush"),
    ("Border", "RightBottomBorderLine", "Border.BorderBrush"),
];

/// What the pieces of a program are made with
struct Made {
    library: PCWSTR,
    /// How the names of its ways in start
    end: &'static str,
    brush: &'static str,
    pieces: &'static [(&'static str, &'static str, &'static str)],
}

fn made() -> Made {
    if *super::IS_TASK_MANAGER {
        Made { library: w!("Windows.UI.Xaml.dll"), end: "VisualDiagConnection", brush: "Windows.UI.Xaml.Media.SolidColorBrush", pieces: &[] }
    } else {
        Made { library: w!("Microsoft.Internal.FrameworkUdk.dll"), end: "WinUIVisualDiagConnection", brush: "Microsoft.UI.Xaml.Media.SolidColorBrush", pieces: &PIECES }
    }
}

/// The row of buttons. In some versions of Windows the piece with its background has no name, but it's right inside this.
const BUTTONS: &str = "CommandBarControl_Wave1";

/// The answer when we ask for a way in
static SITE: Mutex<Option<Site>> = Mutex::new(None);
/// Whoever has this may ask
static ASKING: Mutex<()> = Mutex::new(());
static IS_ON: AtomicBool = AtomicBool::new(false);
/// What we changed, and what was there before
static CHANGED: Mutex<Vec<Changed>> = Mutex::new(Vec::new());

struct Changed {
    /// The only thread that may change it back
    thread: u32,
    piece: Piece,
    property: &'static str,
    /// Nothing if it wasn't set on the piece itself
    before: Option<Brush>,
}
struct Piece(Weak<IInspectable>);
unsafe impl Send for Piece {}
struct Brush(IInspectable);
unsafe impl Send for Brush {}

/// Windows made the connection we asked for.
pub fn connected(site: Site) {
    *lock(&SITE) = Some(site);
}

pub fn set(on: bool) {
    let was_on = IS_ON.swap(on, SeqCst);
    if on {
        look_around();
    } else if was_on {
        safely("undoing the top bar", undo);
    }
}

/// A new window has a new top. This takes a moment, so it never happens on a window's own thread.
pub fn look_around() {
    static IS_LOOKING: AtomicBool = AtomicBool::new(false);
    static AGAIN: AtomicBool = AtomicBool::new(false);
    AGAIN.store(true, SeqCst);
    if IS_LOOKING.swap(true, SeqCst) {
        return;
    }
    thread::spawn(|| {
        while AGAIN.swap(false, SeqCst) && IS_ON.load(SeqCst) {
            safely("the top bar", look);
        }
        IS_LOOKING.store(false, SeqCst);
    });
}

fn look() -> Result<()> {
    let _apartment = init_mta();
    let _only_one = lock(&ASKING);
    let site = connect().ok_or_else(Error::empty)?;
    let service: IVisualTreeService = site.0.cast()?;
    let seen = ComObject::new(Finder { service: Service(site.0.cast()?), seen: AtomicI32::new(0), buttons: Mutex::default() });
    let callback: IVisualTreeServiceCallback = seen.to_interface::<IVisualTreeServiceCallback2>().cast()?;
    unsafe { service.AdviseVisualTreeChange(&callback).ok()? };
    // Windows holds on to every piece it tells us about, so stop listening once it's quiet.
    let clock = Instant::now();
    let mut before = -1;
    while clock.elapsed() < Duration::from_secs(4) && IS_ON.load(SeqCst) {
        let now = seen.seen.load(SeqCst);
        if now == before {
            break;
        }
        before = now;
        sleep(Duration::from_millis(300));
    }
    log!("top bar: looked at {before} pieces");
    unsafe { _ = service.UnadviseVisualTreeChange(&callback) };
    Ok(())
}

/// Asks Windows for a way in. It answers by calling `connected`.
fn connect() -> Option<Site> {
    let made = made();
    if !entry::ask(made.library, made.end, notes::TOP_BAR_ID) {
        return None; // no window with a new top is open
    }
    let clock = Instant::now();
    while clock.elapsed() < Duration::from_secs(2) {
        if let Some(site) = lock(&SITE).take() {
            return Some(site);
        }
        sleep(Duration::from_millis(5));
    }
    None
}

fn undo() -> Result<()> {
    let _only_one = lock(&ASKING);
    let mut changed: Vec<Changed> = lock(&CHANGED).drain(..).collect();
    if changed.is_empty() {
        return Ok(());
    }
    let site = connect();
    for window in windows_in(None) {
        let (mut mine, others): (Vec<_>, Vec<_>) = changed.into_iter().partition(|c| c.thread == thread_of(window));
        changed = others;
        if !mine.is_empty() {
            on_thread_of(window, &mut || {
                for piece in mine.drain(..) {
                    safely("putting the top bar back", || piece.undo(site.as_ref().ok_or_else(Error::empty)?));
                }
            });
        }
        // A thread can have more windows. If this one was too busy, the next one gets a try.
        changed.append(&mut mine);
    }
    log!("top bar: {} pieces left", changed.len());
    // These windows are closed. Letting go of what they had would be the wrong thread.
    core::mem::forget(changed);
    Ok(())
}

impl Changed {
    fn undo(self, site: &Site) -> Result<()> {
        let Some(piece) = self.piece.0.upgrade() else { return Ok(()) };
        let service: IVisualTreeService2 = site.0.cast()?;
        let diagnostics: IXamlDiagnostics = site.0.cast()?;
        unsafe {
            let piece = diagnostics.GetHandleFromIInspectable(&piece)?;
            let mut index = 0;
            service.GetPropertyIndex(piece, &HSTRING::from(self.property), &mut index).ok()?;
            match &self.before {
                Some(brush) => service.SetProperty(piece, diagnostics.RegisterInstance(&brush.0)?, index).ok(),
                None => service.ClearProperty(piece, index).ok(),
            }
        }
    }
}

/// Forgets the pieces of a thread that are gone. They may only be touched there.
fn forget_gone(thread: u32) {
    let gone: Vec<Changed> = lock(&CHANGED).extract_if(.., |c| c.thread == thread && c.piece.0.upgrade().is_none()).collect();
    drop(gone);
}

/// Paints a piece of Task Manager with nothing, without asking for a way in first.
pub fn clear_here(piece: &IInspectable) -> Result<()> {
    if !IS_ON.load(SeqCst) {
        return Ok(());
    }
    let property = Panel::BackgroundProperty()?;
    let before = crate::xaml::local(piece, &property).map(Brush);
    let nothing = SolidColorBrush::CreateInstanceWithColor(Color::default())?;
    piece.cast::<IDependencyObject>()?.SetValue(&property, &nothing)?;
    let thread = unsafe { GetCurrentThreadId() };
    forget_gone(thread);
    lock(&CHANGED).push(Changed { thread, piece: Piece(piece.downgrade()?), property: "Grid.Background", before });
    Ok(())
}

struct Service(IVisualTreeService2);
unsafe impl Send for Service {}
unsafe impl Sync for Service {}

#[implement(IVisualTreeServiceCallback2, Agile = false)]
struct Finder {
    service: Service,
    seen: AtomicI32,
    buttons: Mutex<Vec<InstanceHandle>>,
}

impl Finder {
    /// What was set on the piece itself. What comes from its style comes back without our help.
    fn value_of(&self, piece: InstanceHandle, property: u32) -> Option<Brush> {
        const IS_HANDLE: i64 = 1;
        const LOCAL: i32 = 4;
        unsafe {
            let (mut source_count, mut sources, mut count, mut values) = (0, core::ptr::null_mut(), 0, core::ptr::null_mut());
            self.service.0.GetPropertyValuesChain(piece, &mut source_count, &mut sources, &mut count, &mut values).ok().ok()?;
            if sources.is_null() || values.is_null() {
                return None;
            }
            let sources = core::slice::from_raw_parts(sources, source_count as usize);
            let value = core::slice::from_raw_parts(values, count as usize).iter().find(|v| v.Index == property && !v.Overridden.as_bool())?;
            log!("  value from {} bits {}", sources.get(value.PropertyChainIndex as usize).map_or(-1, |s| s.Source), value.MetadataBits);
            if sources.get(value.PropertyChainIndex as usize)?.Source != LOCAL || value.MetadataBits & IS_HANDLE == 0 {
                return None;
            }
            let handle: InstanceHandle = String::from_utf16_lossy(&value.Value).parse().ok()?;
            self.service.0.cast::<IXamlDiagnostics>().ok()?.GetIInspectableFromHandle(handle).ok().map(Brush)
        }
    }

    /// Paints a piece with nothing.
    fn clear(&self, piece: InstanceHandle, property: &'static str) -> Result<()> {
        if !IS_ON.load(SeqCst) {
            return Ok(()); // it was turned off in the meantime
        }
        let service = &self.service.0;
        unsafe {
            let thread = GetCurrentThreadId();
            let element = service.cast::<IXamlDiagnostics>()?.GetIInspectableFromHandle(piece)?;
            forget_gone(thread);
            // This one may be done already.
            if lock(&CHANGED).iter().any(|c| c.thread == thread && c.property == property && c.piece.0.upgrade().as_ref() == Some(&element)) {
                return Ok(());
            }
            let mut index = 0;
            service.GetPropertyIndex(piece, &HSTRING::from(property), &mut index).ok()?;
            let before = self.value_of(piece, index);
            let nothing = service.CreateInstance(&BSTR::from(made().brush), &BSTR::from("#00000000"))?;
            service.SetProperty(piece, nothing, index).ok()?;
            lock(&CHANGED).push(Changed { thread, piece: Piece(element.downgrade()?), property, before });
        }
        Ok(())
    }
}

impl IVisualTreeServiceCallback_Impl for Finder_Impl {
    fn OnVisualTreeChange(&self, relation: &ParentChildRelation, element: &VisualElement, change: VisualMutationType) -> HRESULT {
        self.seen.fetch_add(1, SeqCst);
        if change == 0 {
            let (kind, name) = (String::from_utf16_lossy(&element.Type), String::from_utf16_lossy(&element.Name));
            log!("piece {kind} #{name} {:X} in {:X}", element.Handle, relation.Parent);
            #[cfg(feature = "dev")]
            if *super::IS_TASK_MANAGER && crate::log::KEEP.load(SeqCst) && let Ok(e) = unsafe { self.service.0.cast::<IXamlDiagnostics>().and_then(|d| d.GetIInspectableFromHandle(element.Handle)) }.and_then(|e| e.cast::<FrameworkElement>()) {
                log!("behind {:X} {kind} #{name} {}x{} {}", element.Handle, e.ActualWidth().unwrap_or(0.0), e.ActualHeight().unwrap_or(0.0), crate::xaml::behind(&e));
            }
            let kind = kind.rsplit('.').next().unwrap_or_default();
            if kind == BUTTONS {
                lock(&self.buttons).push(element.Handle);
            } else if kind == "Grid" && lock(&self.buttons).contains(&relation.Parent) {
                safely("the buttons", || self.clear(element.Handle, "Grid.Background"));
            }
            if *super::IS_TASK_MANAGER && matches!(kind, "Grid" | tasks::PLACE) {
                safely("a page of Task Manager", || {
                    let piece = unsafe { self.service.0.cast::<IXamlDiagnostics>()?.GetIInspectableFromHandle(element.Handle)? };
                    if kind == tasks::PLACE {
                        return tasks::found_place(piece);
                    }
                    if name.is_empty() && tasks::is_background(&piece) { self.clear(element.Handle, "Grid.Background") } else { Ok(()) }
                });
            }
            for (_, _, property) in made().pieces.iter().filter(|(k, n, _)| *k == kind && *n == name) {
                safely(&name, || self.clear(element.Handle, property));
            }
        }
        HRESULT(0) // never let a problem of ours reach Windows
    }
}
impl IVisualTreeServiceCallback2_Impl for Finder_Impl {
    fn OnElementStateChanged(&self, _: InstanceHandle, _: VisualElementState, _: &PCWSTR) -> HRESULT {
        HRESULT(0)
    }
}
