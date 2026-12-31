//! A real window with Windows 11 glass behind it, that draws itself with `Ui`.

use super::{Event, Key, Pointer, State, Ui, paint::*, reader::{self, Reader}};
use crate::app::{self, Wish};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectComposition::*,
            Dwm::*,
            Dxgi::{Common::*, *},
            Gdi::*,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Accessibility::UiaRootObjectId,
            Controls::{MARGINS, WM_MOUSELEAVE},
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
    },
    core::*,
};

/// What's in a window.
pub trait View {
    fn draw(&mut self, ui: &mut Ui);
    /// What's behind that. If only this moves, the rest isn't drawn again.
    fn draw_behind(&mut self, _ui: &mut Ui) {}
    /// How tall the part at the top is that you can move the window with
    fn title_height(&self) -> f32 {
        52.0
    }
    fn uses_glass(&self) -> bool {
        true
    }
    /// The window came to the front.
    fn came_to_front(&mut self) {}
    /// A message for this window only.
    fn message(&mut self, _message: u32, _w: usize, _l: isize) {}
    /// How often something in it changes by itself, in milliseconds. 0 is never.
    fn every(&self) -> u32 {
        0
    }
    /// That time is over. This also happens while nobody can see the window.
    fn tick(&mut self) -> Option<Wish> {
        None
    }
    /// For a widget: the glass behind it, as (blurred, color with how strong it is)
    fn widget_glass(&self) -> (bool, Color) {
        (false, black(0.0))
    }
    /// For a widget: true if you can move it
    fn can_move(&self) -> bool {
        true
    }
    /// For a widget: true if there's something in it to type in
    fn has_text(&self) -> bool {
        false
    }
    /// You moved the window to this place on the screen.
    fn moved(&mut self, _x: i32, _y: i32) -> Option<Wish> {
        None
    }
    /// Someone wants to close the window. If this returns something, that happens instead.
    fn closing(&mut self) -> Option<Wish> {
        None
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Form {
    Normal,
    /// Stays on the desktop, behind all other windows. With its place on the screen, once it has one.
    Widget(Option<(i32, i32)>),
}

#[derive(Clone, Copy)]
pub struct Kind {
    pub form: Form,
    /// Makes everything in it bigger or smaller. 1 is normal.
    pub zoom: f32,
    pub title: PCWSTR,
    pub width: f32,
    pub height: f32,
    /// The smallest size, or nothing for a window that always stays the same size
    pub least: Option<(f32, f32)>,
    /// The window it's in front of. That one waits until this is closed.
    pub owner: Option<HWND>,
}

/// The part that puts pictures on the screen.
struct Screen {
    paint: Painter,
    swap: IDXGISwapChain1,
    _parts: (IDCompositionDevice, IDCompositionTarget, IDCompositionVisual),
}

pub struct Window {
    kind: Kind,
    handle: Cell<HWND>,
    view: RefCell<Box<dyn View>>,
    state: RefCell<State>,
    screen: RefCell<Option<Screen>>,
    size: Cell<(u32, u32)>,
    scale: Cell<f32>,
    is_drawing: Cell<bool>,
    /// See `View::every`
    every: u32,
    /// The first half of a letter that comes in two parts, such as an emoji
    half_letter: Cell<u32>,
    /// The desktop is in front, so a widget has to be on top of it for now
    is_raised: Cell<bool>,
    /// Only there once a screen reader asked for it
    reader: RefCell<Option<Reader>>,
}

const CLASS: PCWSTR = w!("GlowUI window");

/// Our timers
const CLOCK: usize = 1;
const NEXT_FRAME: usize = 2;
const LOOK_AGAIN: usize = 3;
const DRIFT: usize = 4;

/// The kinds of glass Windows can put behind a window
const STRONG_BLUR: i32 = 3;
const NO_GLASS: i32 = 1;

impl Kind {
    /// A normal window with its own title bar
    pub const fn window(title: PCWSTR, width: f32, height: f32, least: Option<(f32, f32)>) -> Self {
        Self { form: Form::Normal, zoom: 1.0, title, width, height, least, owner: None }
    }

    fn is_widget(&self) -> bool {
        matches!(self.form, Form::Widget(_))
    }
}

impl Window {
    pub fn open(kind: Kind, view: Box<dyn View>) -> Result<Rc<Self>> {
        unsafe {
            let module = GetModuleHandleW(None)?.into();
            let icon = LoadImageW(Some(module), PCWSTR(1 as _), IMAGE_ICON, 0, 0, LR_DEFAULTSIZE).map(|i| HICON(i.0)).unwrap_or_default();
            // Only the first one counts. After that it's there already.
            RegisterClassExW(&WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(on_message),
                hInstance: module,
                hIcon: icon,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: CLASS,
                ..Default::default()
            });
            let style = match (kind.least, kind.owner) {
                (Some(_), _) => WS_THICKFRAME | WS_MAXIMIZEBOX | WS_MINIMIZEBOX,
                (None, None) => WS_MINIMIZEBOX,
                (None, Some(_)) => WINDOW_STYLE(0),
            };
            let window = Rc::new(Self {
                kind,
                handle: Cell::default(),
                every: view.every(),
                half_letter: Cell::new(0),
                is_raised: Cell::new(false),
                view: RefCell::new(view),
                state: RefCell::default(),
                screen: RefCell::new(None),
                size: Cell::new((1, 1)),
                scale: Cell::new(1.0),
                is_drawing: Cell::new(false),
                reader: RefCell::default(),
            });
            // Windows holds on to one, until the window is gone.
            let kept = Rc::into_raw(window.clone());
            // There's no WS_SYSMENU, because then Windows draws its own three buttons on the glass.
            let (style, more) = match kind.form {
                Form::Normal => (WS_POPUP | WS_CAPTION | style, WINDOW_EX_STYLE(0)),
                Form::Widget(_) => (WS_POPUP, WS_EX_TOOLWINDOW),
            };
            CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | more, CLASS, kind.title, style, 0, 0, 200, 200, kind.owner, None, Some(module), Some(kept as _))?;
            match kind.form {
                Form::Normal => window.move_to_middle(),
                Form::Widget(place) => window.move_to(place.unwrap_or_default()),
            }
            window.refresh_glass();
            if let Some(owner) = kind.owner {
                let _ = EnableWindow(owner, false);
            }
            Ok(window)
        }
    }

    pub fn handle(&self) -> HWND {
        self.handle.get()
    }

    /// In the middle of the screen, or of the window it belongs to.
    fn move_to_middle(&self) {
        unsafe {
            let monitor = MonitorFromWindow(self.kind.owner.unwrap_or(self.handle()), MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(monitor, &mut info);
            let room = info.rcWork;
            // On another screen the scale can be different, and that's only known once the window is there.
            let _ = SetWindowPos(self.handle(), None, room.left, room.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            let scale = GetDpiForWindow(self.handle()) as f32 / 96.0;
            self.scale.set(scale);
            let mut around = room;
            if let Some(owner) = self.kind.owner {
                let _ = GetWindowRect(owner, &mut around);
            }
            let w = ((self.kind.width * scale) as i32).min(room.right - room.left);
            let h = ((self.kind.height * scale) as i32).min(room.bottom - room.top);
            let x = (around.left + around.right - w) / 2;
            let y = ((around.top + around.bottom - h) / 2).max(room.top);
            let _ = SetWindowPos(self.handle(), None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
    }

    /// Where the top left corner is on your screens
    pub fn place(&self) -> (i32, i32) {
        let mut area = RECT::default();
        unsafe { _ = GetWindowRect(self.handle(), &mut area) };
        (area.left, area.top)
    }

    /// How big it is on a screen at 100%
    pub fn wanted_size(&self) -> (f32, f32) {
        (self.kind.width * self.kind.zoom, self.kind.height * self.kind.zoom)
    }

    /// Puts a widget at a place on the screen, or as close to it as fits.
    pub fn move_to(&self, (x, y): (i32, i32)) {
        unsafe {
            // The place tells which screen it's on, and that one has its own scale.
            let monitor = MonitorFromPoint(POINT { x: x + 8, y: y + 8 }, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(monitor, &mut info);
            let room = info.rcWork;
            let _ = SetWindowPos(self.handle(), None, x.clamp(room.left, room.right - 1), y.clamp(room.top, room.bottom - 1), 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
            let scale = GetDpiForWindow(self.handle()) as f32 / 96.0 * self.kind.zoom;
            self.scale.set(scale);
            let (w, h) = ((self.kind.width * scale).round() as i32, (self.kind.height * scale).round() as i32);
            let (x, y) = (x.min(room.right - w).max(room.left), y.min(room.bottom - h).max(room.top));
            let _ = SetWindowPos(self.handle(), None, x, y, w, h, SWP_NOACTIVATE);
        }
    }

    /// "Show desktop" puts the desktop in front of everything. Widgets belong on it, so they follow.
    pub fn follow_desktop(&self, is_in_front: bool) {
        if self.is_raised.replace(is_in_front) != is_in_front {
            let after = if is_in_front { HWND_TOPMOST } else { HWND_BOTTOM };
            unsafe {
                if !is_in_front {
                    let _ = SetWindowPos(self.handle(), Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
                let _ = SetWindowPos(self.handle(), Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    /// Asks Windows for the glass behind the window, or for none.
    pub fn refresh_glass(&self) {
        let set = |what: DWMWINDOWATTRIBUTE, value: i32| unsafe {
            let _ = DwmSetWindowAttribute(self.handle(), what, &value as *const i32 as _, 4);
        };
        let glass = self.view.try_borrow().is_ok_and(|v| v.uses_glass());
        unsafe { _ = DwmExtendFrameIntoClientArea(self.handle(), &MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 }) };
        set(DWMWA_USE_IMMERSIVE_DARK_MODE, 1);
        set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0);
        if self.kind.is_widget() {
            // The normal kind turns gray as soon as you use another window, and a widget is never the one you use.
            if let Ok((blurs, color)) = self.view.try_borrow().map(|v| v.widget_glass()) {
                old_glass(self.handle(), blurs, color);
            }
        } else {
            set(DWMWA_SYSTEMBACKDROP_TYPE, if glass { STRONG_BLUR } else { NO_GLASS });
        }
    }

    pub fn show(&self) {
        if let Ok(mut view) = self.view.try_borrow_mut() {
            view.came_to_front(); // or the first frame would still show the old things
        }
        unsafe {
            #[cfg(feature = "film")]
            if std::env::var_os("GLOWUI_QUIET").is_some() {
                // For tests: a window that stays out of the way
                let _ = SetWindowPos(self.handle(), None, -5000, 0, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                self.draw(None);
                let _ = ShowWindow(self.handle(), SW_SHOWNA);
                return;
            }
            if self.kind.is_widget() {
                self.draw(None);
                let _ = SetWindowPos(self.handle(), Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                #[cfg(feature = "film")]
                self.follow_desktop(std::env::var_os("GLOWUI_RAISED").is_some());
                return;
            }
            let how = if IsIconic(self.handle()).as_bool() { SW_RESTORE } else { SW_SHOW };
            let mut moves = BOOL(1);
            let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut moves as *mut BOOL as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
            self.state.borrow_mut().is_calm = !moves.as_bool();
            self.draw(None); // so it's never empty
            let _ = ShowWindow(self.handle(), how);
            // The settings window, if that one is open
            let _ = SetForegroundWindow(GetLastActivePopup(self.handle()));
        }
    }

    pub fn hide(&self) {
        unsafe { _ = ShowWindow(self.handle(), SW_HIDE) };
        // Nobody can see it, so give the memory back.
        self.screen.borrow_mut().take();
    }

    pub fn redraw(&self) {
        unsafe {
            if self.kind.is_widget() && self.is_covered() {
                // Nobody sees it, so there's nothing to draw. Look again in a moment.
                SetTimer(Some(self.handle()), LOOK_AGAIN, 400, None);
                return;
            }
            let _ = InvalidateRect(Some(self.handle()), None, false);
        }
    }

    /// True if other windows are on top of all of it.
    fn is_covered(&self) -> bool {
        let mut area = RECT::default();
        unsafe { _ = GetWindowRect(self.handle(), &mut area) };
        let (x, y) = ((area.right - area.left) / 10, (area.bottom - area.top) / 10);
        let places = [(area.left + x, area.top + y), (area.right - x, area.top + y), (area.left + x, area.bottom - y), (area.right - x, area.bottom - y), ((area.left + area.right) / 2, (area.top + area.bottom) / 2)];
        places.into_iter().all(|(x, y)| unsafe {
            let top = GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT);
            if top == self.handle() || top.is_invalid() {
                return false;
            }
            // Some programs keep a window over the whole screen that you can look through.
            let look = GetWindowLongPtrW(top, GWL_EXSTYLE) as u32;
            let mut is_hidden = 0u32;
            let _ = DwmGetWindowAttribute(top, DWMWA_CLOAKED, &mut is_hidden as *mut u32 as _, 4);
            is_hidden == 0 && look & (WS_EX_LAYERED | WS_EX_TRANSPARENT).0 == 0
        })
    }

    pub fn close(&self) {
        let Ok(instead) = self.view.try_borrow_mut().map(|mut v| v.closing()) else { return };
        if let Some(wish) = instead {
            return self.grant(wish);
        }
        unsafe {
            if let Some(owner) = self.kind.owner {
                // Before closing, or Windows brings some other program to the front.
                let _ = EnableWindow(owner, true);
            }
            let _ = DestroyWindow(self.handle());
        }
    }

    pub fn tell(&self, message: u32, w: usize, l: isize) {
        if let Ok(mut view) = self.view.try_borrow_mut() {
            view.message(message, w, l);
        }
        self.redraw();
    }

    // ---- Drawing ----

    fn make_screen(&self) -> Result<Screen> {
        let gpu = Gpu::new()?;
        let (width, height) = self.size.get();
        unsafe {
            let factory: IDXGIFactory2 = gpu.dxgi.GetAdapter()?.GetParent()?;
            let swap = factory.CreateSwapChainForComposition(
                &gpu.d3d,
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: width,
                    Height: height,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    Scaling: DXGI_SCALING_STRETCH,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                    ..Default::default()
                },
                None,
            )?;
            let composition: IDCompositionDevice = DCompositionCreateDevice(&gpu.dxgi)?;
            let target = composition.CreateTargetForHwnd(self.handle(), true)?;
            let visual = composition.CreateVisual()?;
            visual.SetContent(&swap)?;
            target.SetRoot(&visual)?;
            composition.Commit()?;
            Ok(Screen { paint: Painter::new(gpu, self.scale.get())?, swap, _parts: (composition, target, visual) })
        }
    }

    /// Draws the window, and lets it react to something the mouse or keyboard did.
    fn draw(&self, event: Option<Event>) {
        // Some of what a window does makes Windows send it a message, and then we'd be here twice.
        if self.is_drawing.get() || self.view.try_borrow_mut().is_err() || self.state.try_borrow_mut().is_err() {
            self.redraw();
            return;
        }
        self.is_drawing.set(true);
        let mut left = event;
        for _ in 0..2 {
            // If the graphics card was reset, start over with a new link to it.
            if self.draw_once(&mut left, false).is_ok() {
                break;
            }
            self.screen.borrow_mut().take();
        }
        self.is_drawing.set(false);

        if let Some(reader) = &*self.reader.borrow() {
            let state = self.state.borrow();
            reader.update(&state.nodes, state.focus(), &state.status, self.scale.get());
        }
        let (wishes, pointer, is_moving, drifts) = {
            let mut state = self.state.borrow_mut();
            (std::mem::take(&mut state.wishes), state.pointer, state.is_moving, state.drifts)
        };
        if event.is_some() {
            self.show_pointer(pointer);
        }
        if is_moving && self.kind.is_widget() {
            // They're there all day, so they get fewer frames than a window you're using.
            unsafe { SetTimer(Some(self.handle()), NEXT_FRAME, 16, None) };
        } else if is_moving {
            self.redraw();
        } else if drifts {
            unsafe { SetTimer(Some(self.handle()), DRIFT, 16, None) };
        }
        for wish in wishes {
            self.grant(wish);
        }
    }

    /// Only what's behind the page moved.
    fn drift(&self) {
        let is_waiting = unsafe { GetUpdateRect(self.handle(), None, false) }.as_bool();
        let is_hidden = unsafe { !IsWindowVisible(self.handle()).as_bool() || IsIconic(self.handle()).as_bool() };
        let is_quiet = self.state.try_borrow().is_ok_and(|s| s.drifts && !s.is_moving);
        if is_waiting || is_hidden || !is_quiet || self.is_drawing.get() || self.view.try_borrow_mut().is_err() {
            return;
        }
        self.is_drawing.set(true);
        let is_drawn = self.draw_once(&mut None, true).is_ok();
        self.is_drawing.set(false);
        let still_drifts = self.state.borrow().is_in_front && !self.state.borrow().is_moving;
        if is_drawn && still_drifts {
            unsafe { SetTimer(Some(self.handle()), DRIFT, 16, None) };
        } else {
            self.redraw();
        }
    }

    fn draw_once(&self, event: &mut Option<Event>, only_behind: bool) -> Result<()> {
        let mut screen = self.screen.borrow_mut();
        if screen.is_none() {
            *screen = Some(self.make_screen()?);
        }
        let screen = screen.as_mut().ok_or_else(Error::empty)?;
        let (width, height) = self.size.get();
        screen.paint.scale = self.scale.get();
        unsafe {
            let now = screen.swap.GetDesc1()?;
            if (now.Width, now.Height) != (width, height) {
                screen.paint.dc.SetTarget(None);
                screen.swap.ResizeBuffers(0, width, height, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
            }
            let surface: IDXGISurface = screen.swap.GetBuffer(0)?;
            let kind = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let target = screen.paint.dc.CreateBitmapFromDxgiSurface(&surface, Some(&kind))?;
            let mut state = self.state.borrow_mut();
            state.is_maximized = IsZoomed(self.handle()).as_bool();
            state.is_in_front = GetForegroundWindow() == self.handle();
            let view = &mut **self.view.borrow_mut();
            if only_behind {
                draw_behind_on(&screen.paint, &target, view, &mut state, (width, height))?;
            } else {
                draw_on(&screen.paint, &target, view, &mut state, event, (width, height))?;
            }
            screen.paint.dc.SetTarget(None);
            screen.swap.Present(1, DXGI_PRESENT(0)).ok()
        }
    }

    fn show_pointer(&self, pointer: Pointer) {
        let shape = match pointer {
            Pointer::Arrow => IDC_ARROW,
            Pointer::Hand => IDC_HAND,
            Pointer::Cross => IDC_CROSS,
            Pointer::Letters => IDC_IBEAM,
            Pointer::None => {
                unsafe { SetCursor(None) };
                return;
            }
        };
        unsafe {
            if let Ok(shape) = LoadCursorW(None, shape) {
                SetCursor(Some(shape));
            }
        }
    }

    fn grant(&self, wish: Wish) {
        unsafe {
            match wish {
                Wish::Minimize => _ = ShowWindow(self.handle(), SW_MINIMIZE),
                Wish::Maximize => _ = ShowWindow(self.handle(), if IsZoomed(self.handle()).as_bool() { SW_RESTORE } else { SW_MAXIMIZE }),
                Wish::Close => self.close(),
                other => app::grant(other),
            }
        }
    }

    // ---- Messages from Windows ----

    fn place_of(&self, l: LPARAM) -> (f32, f32) {
        let scale = self.scale.get();
        ((l.0 as i16) as f32 / scale, ((l.0 >> 16) as i16) as f32 / scale)
    }

    /// Which part of the window is at a place on the screen: an edge, the title bar, or something inside.
    fn part_at(&self, l: LPARAM) -> u32 {
        let mut area = RECT::default();
        unsafe { _ = GetWindowRect(self.handle(), &mut area) };
        let (x, y) = ((l.0 as i16) as i32 - area.left, ((l.0 >> 16) as i16) as i32 - area.top);
        let scale = self.scale.get();
        if self.kind.least.is_some() && !unsafe { IsZoomed(self.handle()) }.as_bool() {
            let edge = (6.0 * scale) as i32;
            let column = if x < edge { 0 } else if x >= area.right - area.left - edge { 2 } else { 1 };
            let row = if y < edge { 0 } else if y >= area.bottom - area.top - edge { 2 } else { 1 };
            let part = [[HTTOPLEFT, HTTOP, HTTOPRIGHT], [HTLEFT, HTCLIENT, HTRIGHT], [HTBOTTOMLEFT, HTBOTTOM, HTBOTTOMRIGHT]][row][column];
            if part != HTCLIENT {
                return part;
            }
        }
        let at = (x as f32 / scale, y as f32 / scale);
        let title = self.view.try_borrow().map_or(0.0, |v| match self.kind.form {
            Form::Normal => v.title_height(),
            // You can grab a widget anywhere, except where there's something to click.
            Form::Widget(_) if v.can_move() => f32::MAX,
            Form::Widget(_) => 0.0,
        });
        let is_busy = self.state.try_borrow().is_ok_and(|s| s.busy_places.iter().any(|p| p.has(at)));
        if at.1 < title && !is_busy { HTCAPTION } else { HTCLIENT }
    }

    fn react(&self, message: u32, w: WPARAM, l: LPARAM) -> Option<isize> {
        unsafe {
            match message {
                WM_PAINT => {
                    let _ = ValidateRect(Some(self.handle()), None);
                    if IsWindowVisible(self.handle()).as_bool() && !IsIconic(self.handle()).as_bool() {
                        self.draw(None);
                    }
                }
                WM_ERASEBKGND => return Some(1),
                WM_SIZE if w.0 as u32 != SIZE_MINIMIZED => {
                    self.size.set((((l.0 as u32) & 0xFFFF).max(1), ((l.0 as u32) >> 16).max(1)));
                    if IsWindowVisible(self.handle()).as_bool() {
                        self.draw(None);
                    }
                }
                // The whole window is ours to draw, also where the title bar would be.
                WM_NCCALCSIZE if w.0 != 0 => {
                    if IsZoomed(self.handle()).as_bool() {
                        // Windows makes a maximized window a little too big, and expects the edges to be off the screen.
                        let area = &mut (*(l.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                        let x = GetSystemMetrics(SM_CXSIZEFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER);
                        let y = GetSystemMetrics(SM_CYSIZEFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER);
                        *area = RECT { left: area.left + x, top: area.top + y, right: area.right - x, bottom: area.bottom - y };
                    }
                }
                // Without the -1, Windows can draw its own title bar over ours.
                WM_WINDOWPOSCHANGING if self.kind.is_widget() && !self.is_raised.get() => {
                    let place = &mut *(l.0 as *mut WINDOWPOS);
                    place.hwndInsertAfter = HWND_BOTTOM;
                    place.flags &= !SWP_NOZORDER;
                }
                WM_MOUSEACTIVATE if self.kind.is_widget() => {
                    let has_text = self.view.try_borrow().is_ok_and(|v| v.has_text());
                    return Some(if has_text { MA_ACTIVATE } else { MA_NOACTIVATE } as isize);
                }
                WM_EXITSIZEMOVE if self.kind.is_widget() => {
                    let mut area = RECT::default();
                    let _ = GetWindowRect(self.handle(), &mut area);
                    let wish = self.view.try_borrow_mut().ok().and_then(|mut v| v.moved(area.left, area.top));
                    if let Some(wish) = wish {
                        self.grant(wish);
                    }
                }
                WM_NCACTIVATE => return Some(DefWindowProcW(self.handle(), message, w, LPARAM(-1)).0),
                WM_NCHITTEST => return Some(self.part_at(l) as isize),
                WM_GETMINMAXINFO => {
                    let (w, h) = self.kind.least?;
                    let scale = self.scale.get();
                    (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (w * scale) as i32, y: (h * scale) as i32 };
                }
                WM_DPICHANGED => {
                    self.scale.set((w.0 & 0xFFFF) as f32 / 96.0 * self.kind.zoom);
                    let area = &*(l.0 as *const RECT);
                    let _ = SetWindowPos(self.handle(), None, area.left, area.top, area.right - area.left, area.bottom - area.top, SWP_NOZORDER | SWP_NOACTIVATE);
                    self.redraw();
                }
                WM_ACTIVATE => {
                    if w.0 & 0xFFFF != 0
                        && let Ok(mut view) = self.view.try_borrow_mut()
                    {
                        view.came_to_front();
                    }
                    self.redraw();
                    return None;
                }
                WM_MOUSEMOVE => {
                    let mut leave = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.handle(), dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut leave);
                    let (x, y) = self.place_of(l);
                    self.draw(Some(Event::Move(x, y)));
                }
                WM_MOUSELEAVE => self.draw(Some(Event::Leave)),
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                    SetCapture(self.handle());
                    let (x, y) = self.place_of(l);
                    self.draw(Some(Event::Press(x, y)));
                }
                WM_LBUTTONUP => {
                    let (x, y) = self.place_of(l);
                    self.draw(Some(Event::Release(x, y)));
                    let _ = ReleaseCapture();
                }
                // Something else took the mouse while the button was down.
                WM_CAPTURECHANGED => {
                    if self.state.try_borrow().is_ok_and(|s| s.has_mouse_down()) {
                        self.draw(Some(Event::Release(-1e6, -1e6)));
                    }
                }
                WM_MOUSEWHEEL => self.draw(Some(Event::Wheel(((w.0 >> 16) as i16) as f32 / 120.0))),
                WM_SETCURSOR if (l.0 as u32) & 0xFFFF == HTCLIENT => {
                    let pointer = self.state.try_borrow().map_or(Pointer::Arrow, |s| s.pointer);
                    self.show_pointer(pointer);
                    return Some(1);
                }
                WM_KEYDOWN => {
                    let is_down = |key: VIRTUAL_KEY| GetKeyState(key.0 as i32) < 0;
                    let key = match VIRTUAL_KEY(w.0 as u16) {
                        VK_TAB => Key::Tab,
                        VK_RETURN => Key::Enter,
                        VK_SPACE => Key::Space,
                        VK_ESCAPE => Key::Escape,
                        VK_LEFT => Key::Left,
                        VK_RIGHT => Key::Right,
                        VK_UP => Key::Up,
                        VK_DOWN => Key::Down,
                        VK_HOME => Key::Home,
                        VK_END => Key::End,
                        VK_PRIOR => Key::PageUp,
                        VK_NEXT => Key::PageDown,
                        VK_BACK => Key::Backspace,
                        VK_DELETE => Key::Delete,
                        VIRTUAL_KEY(letter @ 0x41..=0x5A) if is_down(VK_CONTROL) && !is_down(VK_MENU) => Key::Command(letter as u8 as char),
                        _ => return None,
                    };
                    self.draw(Some(Event::Key(key, is_down(VK_SHIFT))));
                }
                WM_CHAR if w.0 >= 32 => {
                    let part = w.0 as u32;
                    let whole = match part {
                        0xD800..=0xDBFF => {
                            self.half_letter.set(part);
                            return Some(0);
                        }
                        0xDC00..=0xDFFF => 0x10000 + ((self.half_letter.replace(0) & 0x3FF) << 10 | part & 0x3FF),
                        whole => whole,
                    };
                    if let Some(letter) = char::from_u32(whole) {
                        self.draw(Some(Event::Letter(letter)));
                    }
                }
                WM_GETOBJECT if l.0 as i32 == UiaRootObjectId => {
                    if self.reader.borrow().is_none() {
                        *self.reader.borrow_mut() = Some(Reader::new(self.handle()));
                        self.draw(None);
                    }
                    return self.reader.borrow().as_ref().map(|reader| reader.answer(w, l).0);
                }
                reader::CLICK | reader::SLIDE | reader::FOCUS => {
                    if let Ok(mut state) = self.state.try_borrow_mut() {
                        match message {
                            reader::CLICK => state.asked = w.0 as u64,
                            reader::SLIDE => state.asked_value = Some((w.0 as u64, f64::from_bits(l.0 as u64))),
                            _ => state.set_focus(w.0 as u64),
                        }
                    }
                    self.draw(None);
                }
                WM_CLOSE => self.close(),
                WM_DESTROY => {
                    self.screen.borrow_mut().take();
                    self.reader.borrow_mut().take();
                    app::grant(Wish::Closed(self.handle().0 as isize));
                }
                WM_QUERYENDSESSION => return Some(1),
                WM_SHOWWINDOW if self.every > 0 => {
                    if w.0 != 0 {
                        SetTimer(Some(self.handle()), CLOCK, self.every, None);
                    } else {
                        let _ = KillTimer(Some(self.handle()), CLOCK);
                    }
                    return None;
                }
                WM_TIMER => {
                    if w.0 == CLOCK {
                        let wish = self.view.try_borrow_mut().ok().and_then(|mut v| v.tick());
                        if let Some(wish) = wish {
                            self.grant(wish);
                        }
                    } else {
                        let _ = KillTimer(Some(self.handle()), w.0);
                    }
                    if w.0 == DRIFT {
                        self.drift();
                        return Some(0);
                    }
                    self.redraw();
                }
                WM_APP.. => self.tell(message, w.0, l.0),
                _ => return None,
            }
        }
        Some(0)
    }
}

/// The older way to ask for glass. It can have any color, and it stays while you use another window.
fn old_glass(window: HWND, blurs: bool, color: Color) {
    use windows::Win32::System::LibraryLoader::GetProcAddress;
    #[repr(C)]
    struct Accent {
        kind: i32,
        flags: u32,
        color: u32,
        animation: u32,
    }
    #[repr(C)]
    struct Attribute {
        what: u32,
        data: *const Accent,
        size: usize,
    }
    const ACCENT: u32 = 19;
    // The kind and its flags. Kind 3 used to be a blur too, but now it's only black.
    const CLEAR: (i32, u32) = (2, 2);
    const BLUR: (i32, u32) = (4, 0);
    type Set = unsafe extern "system" fn(HWND, *const Attribute) -> BOOL;
    unsafe {
        let Some(set) = GetModuleHandleW(w!("user32.dll")).ok().and_then(|user| GetProcAddress(user, s!("SetWindowCompositionAttribute"))) else { return };
        let set: Set = std::mem::transmute(set);
        let strength = ((color.a.clamp(0.0, 1.0) * 255.0) as u8).max(1); // without any color there's no blur
        let (kind, flags) = if blurs { BLUR } else { CLEAR };
        let accent = Accent { kind, flags, color: u32::from_le_bytes([color.r, color.g, color.b, strength]), animation: 0 };
        let _ = set(window, &Attribute { what: ACCENT, data: &accent, size: size_of::<Accent>() });
    }
}

/// Runs a view, and once more if something changed, so everything on the picture is up to date.
pub fn draw_on(paint: &Painter, target: &ID2D1Bitmap1, view: &mut dyn View, state: &mut State, event: &mut Option<Event>, size: (u32, u32)) -> Result<()> {
    let (width, height) = (size.0 as f32 / paint.scale, size.1 as f32 / paint.scale);
    unsafe {
        paint.dc.SetTarget(target);
        paint.dc.SetDpi(96.0 * paint.scale, 96.0 * paint.scale);
        paint.dc.BeginDraw();
        paint.next_frame();
        let step = state.step;
        for _ in 0..3 {
            paint.dc.Clear(None);
            let mut ui = Ui::new(paint, state, event.take(), width, height);
            view.draw_behind(&mut ui);
            view.draw(&mut ui);
            ui.finish();
            if !state.needs_another {
                break;
            }
            state.step = step.map(|_| 0.0); // time only passes once
        }
        state.step = step;
        paint.dc.EndDraw(None, None)
    }
}

/// Draws what's behind the page, and then the page as it was.
pub fn draw_behind_on(paint: &Painter, target: &ID2D1Bitmap1, view: &mut dyn View, state: &mut State, size: (u32, u32)) -> Result<()> {
    let (width, height) = (size.0 as f32 / paint.scale, size.1 as f32 / paint.scale);
    unsafe {
        paint.dc.SetDpi(96.0 * paint.scale, 96.0 * paint.scale);
        if state.page.is_none() {
            let page = paint.blank(size.0, size.1)?;
            paint.dc.SetTarget(&page);
            paint.dc.BeginDraw();
            paint.next_frame();
            paint.dc.Clear(None);
            let step = std::mem::replace(&mut state.step, Some(0.0));
            let drifts = state.drifts;
            let mut ui = Ui::new(paint, state, None, width, height);
            view.draw(&mut ui);
            ui.finish_page();
            state.step = step;
            state.drifts |= drifts;
            paint.dc.EndDraw(None, None)?;
            state.page = Some(page);
        }
        paint.dc.SetTarget(target);
        paint.dc.BeginDraw();
        paint.dc.Clear(None);
        let mut ui = Ui::behind(paint, state, width, height);
        view.draw_behind(&mut ui);
        if let Some(page) = &ui.state.page {
            paint.picture(page, rect(0.0, 0.0, width, height), 1.0);
        }
        ui.draw_shine();
        paint.dc.EndDraw(None, None)
    }
}

extern "system" fn on_message(handle: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if message == WM_NCCREATE {
            let window = (*(l.0 as *const CREATESTRUCTW)).lpCreateParams as *const Window;
            (*window).handle.set(handle);
            SetWindowLongPtrW(handle, GWLP_USERDATA, window as isize);
        }
        let pointer = GetWindowLongPtrW(handle, GWLP_USERDATA) as *const Window;
        if pointer.is_null() {
            return DefWindowProcW(handle, message, w, l);
        }
        if message == WM_NCDESTROY {
            SetWindowLongPtrW(handle, GWLP_USERDATA, 0);
            drop(Rc::from_raw(pointer));
            return DefWindowProcW(handle, message, w, l);
        }
        // Keep it alive while it works, because it can close itself.
        Rc::increment_strong_count(pointer);
        let window = Rc::from_raw(pointer);
        match window.react(message, w, l) {
            Some(answer) => LRESULT(answer),
            None => DefWindowProcW(handle, message, w, l),
        }
    }
}
