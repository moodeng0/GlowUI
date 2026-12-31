//! Starts everything up, and shuts it all down again.

use crate::{
    extras::{
        apps::Apps,
        music::{Button, Music, Player, Wanted},
        weather::Station,
        widgets::{self, Places, Widgets, same_place, screen_at},
    },
    folders::{look::for_helper, settings_app::SettingsStyler, styler::{FolderStyler, is_explorers}, task_manager::{self, TaskNews, TaskStyler}},
    settings::{STARTED_BY_WINDOWS, Settings},
    setup, system,
    taskbar::styler::{News, State, Styler, popups_behind},
    tray::Tray,
    updates::Updater,
    ui::window::{Form, Kind, Window},
    views::{main_view::MainView, setup_view::SetupView, widget_view::WidgetView},
};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::mpsc::{Receiver, channel},
};
use windows::{
    Win32::{
        Foundation::*,
        Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT},
        System::{Com::*, Threading::*},
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
    core::*,
};

/// Something a view wants from the window or from the app. It happens after drawing is done.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wish {
    Minimize,
    Maximize,
    Close,
    /// Close to the tray
    Hide,
    /// Everything you picked, in one file
    SaveBackup,
    OpenBackup,
    /// Lets you pick pictures. They come back with `PICTURES`.
    Pick(Pictures),
    /// Other widgets, or another look for them
    ShowWidgets,
    /// The same ones, but something in them changed
    RedrawWidgets,
    /// You moved one, and the same one on your other screens follows.
    PlaceWidgets,
    /// All of them back in a row
    TidyWidgets,
    /// The timer is done.
    Ring,
    /// The glass or its color changed
    Refresh,
    Quit,
    /// A window is gone
    Closed(isize),
}

/// What you can pick a picture for
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pictures {
    Wallpaper,
    Widget,
    Cursor,
}

impl Pictures {
    pub const ALL: [Pictures; 3] = [Pictures::Wallpaper, Pictures::Widget, Pictures::Cursor];
}

/// The thread for the taskbar has news.
pub const NEWS: u32 = WM_APP + 1;
/// "Everything back to normal" in the tray menu
pub const USE_NORMAL: u32 = WM_APP + 2;
/// The thread for folder windows has news.
pub const FOLDER_NEWS: u32 = WM_APP + 3;
/// There's another song.
pub const SONG: u32 = WM_APP + 4;
/// A backup was opened. `App::take_backup` has it.
pub const BACKUP: u32 = WM_APP + 5;
/// You picked pictures. `App::take_pictures` has them, and the number says what they're for.
pub const PICTURES: u32 = WM_APP + 6;
/// The thread for Task Manager has news.
pub const TASK_NEWS: u32 = WM_APP + 7;

/// For tests: opens something that search can find.
#[cfg(feature = "film")]
pub const OPEN_FOUND: u32 = WM_APP + 50;

pub type Shared<T> = Rc<RefCell<T>>;

/// Everything that works on a thread of its own.
pub struct Workers {
    pub taskbar: Styler,
    pub folders: FolderStyler,
    pub settings_app: SettingsStyler,
    pub tasks: TaskStyler,
    pub player: Player,
    pub weather: Station,
}

impl Workers {
    #[cfg(feature = "film")]
    pub fn pretend() -> Self {
        Self { taskbar: Styler::pretend(), folders: FolderStyler::pretend(), settings_app: SettingsStyler::pretend(), tasks: TaskStyler::pretend(), player: Player::pretend(), weather: Station::pretend() }
    }

    /// Only listens to your music while something shows it.
    pub fn listen(&self, music: &Music, widgets: &Widgets) {
        let (has_song, has_lyrics) = (widgets.has(widgets::Kind::Music), widgets.has(widgets::Kind::Lyrics));
        self.player.listen(Wanted {
            is_on: music.is_on || has_song || has_lyrics,
            only_spotify: music.only_spotify,
            lyrics: music.is_on && music.shows_lyrics || has_lyrics,
        });
    }
}

enum AllNews {
    Taskbar(News),
    Folders(State),
    Tasks(TaskNews),
    Song,
    Weather,
}

/// A widget on your desktop
struct Shown {
    window: Rc<Window>,
    /// The same one as the one before it, on another screen
    is_copy: bool,
}

pub struct App {
    settings: Shared<Settings>,
    workers: Rc<Workers>,
    news: Receiver<AllNews>,
    main: Rc<Window>,
    widgets: RefCell<Vec<Shown>>,
    backup: RefCell<Option<Settings>>,
    pictures: RefCell<Vec<PathBuf>>,
    tray: Tray,
    pub updater: Updater,
    is_quitting: Cell<bool>,
}

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}

pub fn current() -> Option<Rc<App>> {
    APP.with(|app| app.borrow().clone())
}

pub fn run(words: &[String]) {
    unsafe { _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let is_removing = words.iter().any(|word| word == setup::REMOVE);
    if is_removing || setup::is_setup_copy() {
        run_setup(is_removing);
    } else {
        run_app(words);
    }
}

fn run_setup(is_removing: bool) {
    let Some(open) = Signal::listen(setup::SETUP_SIGNAL) else { return };
    let title = if is_removing { w!("Remove GlowUI") } else { w!("GlowUI Setup") };
    let kind = Kind::window(title, 800.0, 480.0, None);
    let Ok(window) = Window::open(kind, Box::new(SetupView::new(is_removing))) else { return complain() };
    window.show();
    wait_for_messages(&[(&open, &|| window.show())]);
}

fn run_app(words: &[String]) {
    let has = |word: &str| words.iter().any(|w| w == word);
    if has(setup::UPDATED) && !setup::take_over() {
        return; // the old one is still there, and carries on
    }
    let Some(open) = Signal::listen(setup::OPEN_SIGNAL) else { return };
    let Some(close) = Signal::listen(setup::CLOSE_SIGNAL) else { return };
    setup::clear_leftovers();
    let settings = Rc::new(RefCell::new(Settings::load()));
    let Ok(tray) = Tray::new() else { return complain() };
    let (sender, news) = channel();
    let inbox = tray.window().0 as isize;
    let tell = move |news| {
        let _ = sender.send(news);
        unsafe { _ = PostMessageW(Some(HWND(inbox as _)), NEWS, WPARAM(0), LPARAM(0)) };
    };
    let (to_folders, to_tasks, to_music, to_weather) = (tell.clone(), tell.clone(), tell.clone(), tell.clone());
    let workers = Rc::new(Workers {
        taskbar: Styler::start(inbox, move |news| tell(AllNews::Taskbar(news))),
        folders: FolderStyler::start(move |state| to_folders(AllNews::Folders(state))),
        settings_app: SettingsStyler::start(),
        tasks: TaskStyler::start(move |news| to_tasks(AllNews::Tasks(news))),
        player: Player::start(move || to_music(AllNews::Song)),
        weather: Station::new(move || to_weather(AllNews::Weather)),
    });
    let kind = Kind::window(w!("GlowUI"), 1120.0, 740.0, Some((1080.0, 600.0)));
    let view = MainView::new(settings.clone(), workers.clone());
    let Ok(main) = Window::open(kind, Box::new(view)) else { return complain() };
    {
        let settings = settings.borrow();
        workers.taskbar.apply(settings.look(), settings.corner(), settings.music, None);
        workers.folders.apply(for_helper(&settings.windows, &settings.explorer));
        workers.settings_app.apply(&settings.windows);
        workers.tasks.apply(&settings.windows, false);
        workers.listen(&settings.music, &settings.widgets);
        settings.apps.apply();
    }

    let starts_hidden = has(setup::HIDDEN) || has(STARTED_BY_WINDOWS) && settings.borrow().start_hidden;
    let app = Rc::new(App { settings, workers, news, main, widgets: RefCell::default(), backup: RefCell::default(), pictures: RefCell::default(), updater: Updater::start(tray.window()), tray, is_quitting: Cell::new(false) });
    APP.with(|current| *current.borrow_mut() = Some(app.clone()));
    app.show_widgets();
    let watch = watch_front_window();
    if !starts_hidden {
        app.open();
    }
    if has(setup::UPDATED) {
        app.tray.say(concat!("GlowUI is now ", env!("CARGO_PKG_VERSION")), "Your settings are the same as before.");
    }
    wait_for_messages(&[(&close, &|| app.quit()), (&open, &|| app.open())]);

    unsafe { _ = UnhookWinEvent(watch) };
    APP.with(|current| current.borrow_mut().take());
}

fn complain() {
    let words = w!("GlowUI couldn't open its window. Restarting your PC usually helps.");
    unsafe { MessageBoxW(None, words, w!("GlowUI"), MB_ICONERROR) };
}

impl App {
    pub fn open(&self) {
        if !self.is_quitting.get() {
            self.main.show();
        }
    }

    pub fn settings(&self) -> &Shared<Settings> {
        &self.settings
    }

    pub fn is_open(&self) -> bool {
        unsafe { IsWindowVisible(self.main.handle()) }.as_bool()
    }

    /// An automatic update waits until you're done.
    pub fn is_in_use(&self) -> bool {
        self.is_open()
    }

    pub fn tray(&self) -> &Tray {
        &self.tray
    }

    pub fn use_normal(&self) {
        self.main.tell(USE_NORMAL, 0, 0);
        self.show_widgets();
    }

    pub fn hear_news(&self) {
        while let Ok(news) = self.news.try_recv() {
            match news {
                AllNews::Taskbar(News::State(state)) => self.main.tell(NEWS, state as usize, 0),
                AllNews::Taskbar(News::Moved(could)) => self.main.tell(NEWS, 10 + could as usize, 0),
                AllNews::Taskbar(News::ClosedGlowbar) => {
                    self.tray.tip(w!("GlowUI closed Glowbar"), w!("Both change your taskbar, so only one can run. Everything Glowbar does is in GlowUI too."));
                }
                AllNews::Folders(state) => self.main.tell(FOLDER_NEWS, state as usize, 0),
                AllNews::Tasks(news) => self.main.tell(TASK_NEWS, news.permission as usize, news.is_free as isize | (news.is_given as isize) << 1),
                AllNews::Song => {
                    self.workers.taskbar.song(self.workers.player.now());
                    self.main.tell(SONG, 0, 0);
                    self.redraw_widgets();
                }
                AllNews::Weather => self.redraw_widgets(),
            }
        }
    }

    /// You clicked a button of the song on the taskbar.
    pub fn press(&self, which: usize) {
        if let Some(button) = [Button::Back, Button::Play, Button::Next].get(which) {
            self.workers.player.press(*button);
        }
    }

    /// The screens changed, or Windows has a new taskbar.
    pub fn check(&self, is_new: bool) {
        self.workers.taskbar.check(is_new);
        self.workers.folders.check();
        self.show_widgets(); // they may be on a screen that's gone
    }

    pub fn take_pictures(&self) -> Vec<PathBuf> {
        self.pictures.take()
    }

    pub fn take_backup(&self) -> Option<Settings> {
        self.backup.take()
    }

    pub fn quit(&self) {
        if self.is_quitting.replace(true) {
            return;
        }
        self.main.hide();
        self.tray.remove();
        self.close_widgets();
        Apps::default().apply(); // nothing is see-through anymore
        self.workers.folders.stop();
        self.workers.settings_app.stop();
        self.workers.tasks.stop();
        self.workers.taskbar.stop();
        unsafe { PostQuitMessage(0) };
    }

    fn hide(&self) {
        self.main.hide();
        let mut settings = self.settings.borrow_mut();
        if !std::mem::replace(&mut settings.has_shown_tray_tip, true) {
            settings.save();
            self.tray.tip(w!("GlowUI is still running"), w!("It keeps your look. Right-click this icon to exit."));
        }
    }

    // ---- Widgets ----

    fn close_widgets(&self) {
        let widgets = self.widgets.take();
        widgets.iter().for_each(|w| w.window.close());
    }

    fn redraw_widgets(&self) {
        self.widgets.borrow().iter().for_each(|w| w.window.redraw());
    }

    fn tidy_widgets(&self) {
        {
            let mut settings = self.settings.borrow_mut();
            settings.widgets.list.iter_mut().for_each(|w| w.place = None);
            settings.save();
        }
        self.show_widgets();
    }

    fn show_widgets(&self) {
        self.close_widgets();
        if self.is_quitting.get() {
            return;
        }
        let look = self.settings.borrow().widgets.clone();
        let zoom = look.size.clamp(widgets::SIZE.0, widgets::SIZE.1) as f32;
        let screens = system::monitors();
        // You may have unplugged the one you picked.
        let Some(start) = screens.get(look.screen).or(screens.first()) else { return };
        let mut free = Places::new(start, zoom);
        let others = if look.is_everywhere { screens.len() - 1 } else { 0 };
        for widget in &look.list {
            let (width, height) = widget.kind.size(&look);
            let place = widget.place.unwrap_or_else(|| free.next(width, height));
            for i in 0..=others {
                let is_copy = i > 0;
                let kind = Kind { form: Form::Widget(Some(place)), zoom, ..Kind::window(w!("GlowUI widget"), width, height, None) };
                let view = WidgetView::new(widget.kind, self.settings.clone(), self.workers.clone(), is_copy);
                if let Ok(window) = Window::open(kind, Box::new(view)) {
                    self.widgets.borrow_mut().push(Shown { window, is_copy });
                }
            }
        }
        self.place_copies();
        self.widgets.borrow().iter().for_each(|w| w.window.show());
    }

    /// Puts the copies on the other screens in the same place as the first one.
    fn place_copies(&self) {
        let screens = system::monitors();
        let widgets = self.widgets.borrow();
        let mut first = None;
        let mut free: Vec<usize> = Vec::new();
        for shown in widgets.iter() {
            if !shown.is_copy {
                let place = shown.window.place();
                let home = screen_at(&screens, place);
                free = (0..screens.len()).filter(|&i| i != home).rev().collect();
                first = Some((place, home));
            } else if let (Some((place, home)), Some(there)) = (first, free.pop()) {
                shown.window.move_to(same_place(place, shown.window.wanted_size(), &screens[home], &screens[there]));
            }
        }
    }

    fn ring(&self) {
        unsafe { _ = PlaySoundW(w!(r"C:\Windows\Media\Alarm01.wav"), None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT) };
        self.tray.tip(w!("Time's up"), w!("Your timer is done."));
    }

    fn pick(&self, what: Pictures) {
        let picked = system::ask_for_pictures(self.main.handle(), what == Pictures::Widget);
        if !picked.is_empty() {
            *self.pictures.borrow_mut() = picked;
            self.main.tell(PICTURES, what as usize, 0);
        }
    }

    // ---- Backups ----

    fn save_backup(&self) {
        let text = self.settings.borrow().backup();
        if let Some(path) = system::ask_for_file(self.main.handle(), true)
            && std::fs::write(path, text).is_err()
        {
            self.explain(w!("GlowUI couldn't save the file there. Try another folder."));
        }
    }

    fn open_backup(&self) {
        let Some(path) = system::ask_for_file(self.main.handle(), false) else { return };
        match std::fs::read_to_string(path).ok().and_then(|text| Settings::read(&text)) {
            Some(backup) => {
                *self.backup.borrow_mut() = Some(backup);
                self.main.tell(BACKUP, 0, 0);
            }
            None => self.explain(w!("That file isn't a backup from GlowUI.")),
        }
    }

    fn explain(&self, words: PCWSTR) {
        unsafe { MessageBoxW(Some(self.main.handle()), words, w!("GlowUI"), MB_ICONINFORMATION) };
    }
}

pub fn grant(wish: Wish) {
    let Some(app) = current() else {
        // Only setup runs without the app.
        if matches!(wish, Wish::Closed(_)) {
            unsafe { PostQuitMessage(0) };
        }
        return;
    };
    match wish {
        Wish::Hide => app.hide(),
        Wish::SaveBackup => app.save_backup(),
        Wish::OpenBackup => app.open_backup(),
        Wish::Pick(what) => app.pick(what),
        Wish::ShowWidgets => app.show_widgets(),
        Wish::RedrawWidgets => app.redraw_widgets(),
        Wish::PlaceWidgets => app.place_copies(),
        Wish::TidyWidgets => app.tidy_widgets(),
        Wish::Ring => app.ring(),
        Wish::Quit => app.quit(),
        Wish::Refresh => {
            app.main.refresh_glass();
            app.main.redraw();
        }
        Wish::Closed(_) | Wish::Minimize | Wish::Maximize | Wish::Close => {}
    }
}

// ---- The window in front ----

/// Tells us when another window comes to the front. Some pop-ups can only be reached while they're open, folders can
/// have an Explorer of their own, and new windows of other programs may have to be see-through.
fn watch_front_window() -> HWINEVENTHOOK {
    unsafe extern "system" fn came_to_front(_: HWINEVENTHOOK, _: u32, window: HWND, _: i32, _: i32, _: u32, _: u32) {
        let Some(app) = current() else { return };
        let Ok(settings) = app.settings.try_borrow() else { return };
        let corner = settings.corner();
        if corner.popups.is_on() || corner.quick.is_on() {
            popups_behind(window.0 as isize, &corner).into_iter().for_each(|process| app.workers.taskbar.popup_opened(process));
        }
        if settings.windows.is_on() && class_of(window) == "ApplicationFrameWindow" {
            app.workers.settings_app.opened();
        }
        if settings.windows.task_manager && class_of(window) == task_manager::CLASS {
            app.workers.tasks.opened();
        }
        if is_explorers(window.0 as isize) {
            app.workers.folders.check();
        }
        if settings.apps.is_on {
            settings.apps.apply_to(window);
        }
        drop(settings);
        let is_desktop = is_desktop(window);
        app.widgets.borrow().iter().for_each(|w| w.window.follow_desktop(is_desktop));
    }
    unsafe { SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(came_to_front), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS) }
}

fn class_of(window: HWND) -> String {
    let mut name = [0u16; 64];
    let length = unsafe { GetClassNameW(window, &mut name) } as usize;
    String::from_utf16_lossy(&name[..length])
}

fn is_desktop(window: HWND) -> bool {
    matches!(class_of(window).as_str(), "Progman" | "WorkerW")
}

// ---- Signals from other copies of GlowUI ----

struct Signal(HANDLE);

impl Signal {
    /// Waits for a signal from another copy. If another copy is already waiting for the same one, this sends it the
    /// signal instead (so it shows its window) and returns nothing.
    fn listen(name: PCWSTR) -> Option<Self> {
        unsafe {
            let Ok(signal) = CreateEventW(None, false, false, name) else {
                let words = w!("GlowUI is already open, but it was started as administrator. Look for its icon near the clock.");
                MessageBoxW(None, words, w!("GlowUI"), MB_ICONINFORMATION);
                return None;
            };
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let _ = SetEvent(signal);
                let _ = CloseHandle(signal);
                return None;
            }
            Some(Self(signal))
        }
    }
}

impl Drop for Signal {
    fn drop(&mut self) {
        unsafe { _ = CloseHandle(self.0) };
    }
}

/// Runs until the app closes.
fn wait_for_messages(signals: &[(&Signal, &dyn Fn())]) {
    let handles: Vec<HANDLE> = signals.iter().map(|(signal, _)| signal.0).collect();
    let mut message = MSG::default();
    unsafe {
        loop {
            let first = MsgWaitForMultipleObjectsEx(Some(&handles), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE).0 as usize;
            if let Some((_, act)) = signals.get(first) {
                act();
            }
            // One at a time, so signals get their turn while something on the window is moving.
            if PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    return;
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}
