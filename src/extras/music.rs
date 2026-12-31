//! What's playing right now, and the buttons for it. Windows knows this from every player that shows its song next to
//! the volume, such as Spotify. Only lyrics go online, and those are off until you switch them on.

use super::{online::{self, Verse}, palette};
use crate::{
    system::{self, Folder},
    taskbar::look::as_hex,
    ui::paint::{Color, rgb},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::Duration,
};
use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Storage::Streams::DataReader,
    Win32::{Graphics::Imaging::*, System::{Com::*, SystemInformation::{GetSystemTimeAsFileTime, GetTickCount64}}},
    core::*,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    /// Left, or at the top of a taskbar on the side of the screen
    #[default]
    Start,
    /// Next to the clock
    End,
}

/// What moves while a song plays
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Motion {
    #[default]
    None,
    /// Small bars that go up and down
    Bars,
    /// The cover turns
    Record,
    /// Rings of light around the cover
    Pulse,
}

impl Motion {
    pub const ALL: [(Motion, &str); 4] = [(Motion::None, "Off"), (Motion::Bars, "Bars"), (Motion::Record, "Record"), (Motion::Pulse, "Pulse")];
}

/// How it looks on the taskbar
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Music {
    pub is_on: bool,
    pub side: Side,
    pub shows_cover: bool,
    pub shows_artist: bool,
    pub shows_buttons: bool,
    /// Ignores videos in your browser and other players
    pub only_spotify: bool,
    /// How wide the words can get
    pub width: f64,
    pub motion: Motion,
    /// Words that don't fit slide by
    pub slides: bool,
    /// A thin line that shows how far the song is
    pub shows_line: bool,
    /// What's being sung, instead of the artist. This one goes online.
    pub shows_lyrics: bool,
    pub lyrics_glow: bool,
    /// Everything that moves or glows is in the color of the cover, unless you pick your own.
    pub has_own_color: bool,
    #[serde(with = "as_hex")]
    pub color: Color,
    /// Not on your other screens
    pub only_main_screen: bool,
}

pub const WIDTH: (f64, f64) = (60.0, 420.0);

impl Default for Music {
    fn default() -> Self {
        Self { is_on: false, side: Side::Start, shows_cover: true, shows_artist: true, shows_buttons: true, only_spotify: false, width: 150.0,
            motion: Motion::None,
            slides: false,
            shows_line: false,
            shows_lyrics: false,
            lyrics_glow: true,
            has_own_color: false,
            color: rgb(0x5CF0FF),
            only_main_screen: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Back,
    Play,
    Next,
}

/// Where a song was at some moment. The rest is counting on from there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spot {
    /// In milliseconds
    pub at: i32,
    /// When that was, in Windows' own count of milliseconds
    pub tick: i64,
    /// How long the song is, or 0 if the player doesn't say
    pub length: i32,
}

/// In videos time only passes from one frame to the next.
#[cfg(feature = "film")]
pub static FILM_TICK: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(-1);

pub fn tick() -> i64 {
    #[cfg(feature = "film")]
    if let now @ 0.. = FILM_TICK.load(std::sync::atomic::Ordering::Relaxed) {
        return now;
    }
    (unsafe { GetTickCount64() }) as i64
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    /// A small picture of the cover
    pub cover: Option<PathBuf>,
    pub is_playing: bool,
    /// What the cover is about, bright enough to glow
    pub color: Option<Color>,
    pub spot: Spot,
    /// Only if you want lyrics, and somebody wrote them down
    pub lyrics: Option<Arc<Vec<Verse>>>,
    /// The line they're at
    pub verse: Option<usize>,
}

impl Track {
    /// How far it is now, in milliseconds
    pub fn now(&self) -> i32 {
        let passed = if self.is_playing { tick() - self.spot.tick } else { 0 };
        let most = if self.spot.length > 0 { self.spot.length } else { i32::MAX };
        (self.spot.at as i64 + passed).clamp(0, most as i64) as i32
    }

    /// The words they're singing now, if there are any
    pub fn sung(&self) -> Option<&Verse> {
        self.lyrics.as_ref()?.get(self.verse?)
    }

    fn verse_now(&self) -> Option<usize> {
        let now = self.now();
        self.lyrics.as_ref()?.iter().rposition(|v| v.at <= now + EARLY)
    }

    fn started(&self) -> i64 {
        self.spot.tick - self.spot.at as i64
    }

    /// True if it's worth telling everyone. Players round their times, so a small jump doesn't count.
    fn differs(&self, other: &Self) -> bool {
        const SMALL: i64 = 350;
        let has_jumped = if self.is_playing { (self.started() - other.started()).abs() > SMALL } else { self.spot.at != other.spot.at };
        let same_lyrics = match (&self.lyrics, &other.lyrics) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        has_jumped
            || !same_lyrics
            || (&self.title, &self.artist, &self.cover, self.is_playing, self.spot.length, self.verse)
                != (&other.title, &other.artist, &other.cover, other.is_playing, other.spot.length, other.verse)
    }
}

/// What somebody wants to know about the music
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub is_on: bool,
    pub only_spotify: bool,
    pub lyrics: bool,
}

enum Job {
    /// Something about the song changed
    Look,
    Press(Button),
    Listen(Wanted),
    /// The lyrics of a song came in, or there are none
    Lyrics(Song, Option<Arc<Vec<Verse>>>),
}

/// A title and an artist
type Song = (String, String);

/// Listens on a thread of its own, but only while something needs it.
pub struct Player {
    jobs: Sender<Job>,
    now: Arc<Mutex<Option<Track>>>,
}

impl Player {
    /// `tell` runs on the other thread, each time there's something new.
    pub fn start(tell: impl Fn() + Send + 'static) -> Self {
        let (jobs, inbox) = channel();
        let now = Arc::new(Mutex::new(None));
        let (sender, shared) = (jobs.clone(), now.clone());
        let _ = thread::Builder::new().name("music".into()).spawn(move || Listener { sender, shared, tell, manager: None, session: None, wanted: Wanted::default(), lyrics: HashMap::new() }.run(inbox));
        Self { jobs, now }
    }

    /// One that always plays the same song.
    #[cfg(feature = "film")]
    pub fn pretend() -> Self {
        // Made up, so nobody's words are in the videos.
        let words = ["The windows shine tonight", "Every light is on", "Blue across the taskbar", "Until the night is gone"];
        let verses = (0..60).map(|i| Verse { at: i * 2600, length: 2100, text: words[i as usize % words.len()].into() }).collect();
        let cover = std::env::var_os("GLOWUI_COVER").map(PathBuf::from);
        let color = cover.as_ref().and_then(|c| cover_color(c));
        let track = Track {
            title: "Midnight Glass".into(),
            artist: "The Wallpapers".into(),
            cover,
            is_playing: true,
            color: color.or(Some(rgb(0x5CF0FF))),
            spot: Spot { at: 61_000, tick: 0, length: 156_000 },
            lyrics: Some(Arc::new(verses)),
            verse: Some(23),
        };
        Self { jobs: channel().0, now: Arc::new(Mutex::new(Some(track))) }
    }

    pub fn listen(&self, wanted: Wanted) {
        let _ = self.jobs.send(Job::Listen(wanted));
    }

    pub fn press(&self, button: Button) {
        let _ = self.jobs.send(Job::Press(button));
    }

    pub fn now(&self) -> Option<Track> {
        #[allow(unused_mut)]
        let mut track = self.now.lock().unwrap_or_else(|e| e.into_inner()).clone();
        // There's nobody to wait for the next line in a video.
        #[cfg(feature = "film")]
        if let Some(track) = &mut track
            && FILM_TICK.load(std::sync::atomic::Ordering::Relaxed) >= 0
        {
            track.verse = track.verse_now();
        }
        track
    }
}

struct Listener<T: Fn()> {
    sender: Sender<Job>,
    shared: Arc<Mutex<Option<Track>>>,
    tell: T,
    manager: Option<Manager>,
    /// The player we listen to, with its name
    session: Option<(Session, String)>,
    wanted: Wanted,
    /// What was found for the last few songs. Nothing while we're still looking, and also if there are none.
    lyrics: HashMap<Song, Option<Arc<Vec<Verse>>>>,
}

impl<T: Fn()> Listener<T> {
    fn run(mut self, inbox: Receiver<Job>) {
        unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
        loop {
            let job = match self.until_next_verse() {
                Some(time) => inbox.recv_timeout(time),
                None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            let job = match job {
                Ok(job) => job,
                Err(RecvTimeoutError::Timeout) => {
                    let now = self.now();
                    self.share(now);
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return,
            };
            match job {
                Job::Press(button) => _ = self.press(button),
                Job::Lyrics(song, verses) => {
                    self.lyrics.insert(song, verses);
                    let now = self.now();
                    self.share(now);
                }
                Job::Listen(wanted) => {
                    self.wanted = wanted;
                    if !wanted.is_on {
                        (self.manager, self.session) = (None, None);
                        self.share(None);
                        continue;
                    }
                    if self.manager.is_none() {
                        self.manager = self.connect().ok();
                    }
                    self.look();
                }
                Job::Look => {
                    // Players say the same thing many times in a row. Once is enough.
                    let mut waiting = Vec::new();
                    while let Ok(job) = inbox.try_recv() {
                        if !matches!(job, Job::Look) {
                            waiting.push(job);
                        }
                    }
                    self.look();
                    for job in waiting {
                        let _ = self.sender.send(job);
                    }
                }
            }
        }
    }

    fn connect(&self) -> Result<Manager> {
        let manager = Manager::RequestAsync()?.join()?;
        let sender = self.sender.clone();
        manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            let _ = sender.send(Job::Look);
            Ok(())
        }))?;
        let sender = self.sender.clone();
        manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            let _ = sender.send(Job::Look);
            Ok(())
        }))?;
        Ok(manager)
    }

    fn look(&mut self) {
        if self.manager.is_none() {
            return;
        }
        let track = self.choose().ok().and_then(|_| self.read().ok());
        self.share(track);
    }

    fn now(&self) -> Option<Track> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn share(&mut self, track: Option<Track>) {
        let track = track.map(|track| self.with_lyrics(track));
        let mut now = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        let is_new = match (&*now, &track) {
            (Some(old), Some(new)) => new.differs(old),
            (None, None) => false,
            _ => true,
        };
        if is_new {
            *now = track;
            drop(now);
            (self.tell)();
        }
    }

    // ---- Lyrics ----

    /// Adds the lyrics if we have them, and the line they're singing. Starts looking for them if we don't.
    fn with_lyrics(&mut self, mut track: Track) -> Track {
        const KEEP: usize = 40;
        (track.lyrics, track.verse) = (None, None);
        if !self.wanted.lyrics {
            return track;
        }
        let song = (track.title.clone(), track.artist.clone());
        match self.lyrics.get(&song) {
            Some(found) => track.lyrics = found.clone(),
            None => {
                if self.lyrics.len() >= KEEP {
                    self.lyrics.clear();
                }
                self.lyrics.insert(song.clone(), None);
                // The internet can be slow, and the buttons should keep working.
                let (sender, length) = (self.sender.clone(), track.spot.length);
                let _ = thread::Builder::new().name("lyrics".into()).spawn(move || {
                    unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
                    let found = online::lyrics(&song.0, &song.1, length).map(Arc::new);
                    let _ = sender.send(Job::Lyrics(song, found));
                });
            }
        }
        track.verse = track.verse_now();
        track
    }

    fn until_next_verse(&self) -> Option<Duration> {
        let track = self.now().filter(|t| t.is_playing)?;
        let next = track.verse.map_or(0, |v| v + 1);
        let at = track.lyrics.as_ref()?.get(next)?.at;
        Some(Duration::from_millis((at - EARLY - track.now()).max(15) as u64))
    }

    /// Spotify first, then whatever is playing, then what Windows thinks matters most.
    fn choose(&mut self) -> Result<()> {
        let manager = self.manager.as_ref().ok_or_else(Error::empty)?;
        let mut all: Vec<(Session, String)> = Vec::new();
        for session in manager.GetSessions()? {
            let name = session.SourceAppUserModelId()?.to_string_lossy().to_lowercase();
            all.push((session, name));
        }
        let is_spotify = |(_, name): &&(Session, String)| name.contains("spotify");
        let plays = |(session, _): &&(Session, String)| session.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == Status::Playing);
        let mut best = all.iter().find(is_spotify);
        if !self.wanted.only_spotify {
            if !best.as_ref().is_some_and(plays) {
                best = all.iter().find(plays).or(best);
            }
            best = best.or(all.first());
        }
        let Some((session, name)) = best else {
            self.session = None;
            return Err(Error::empty());
        };
        if self.session.as_ref().is_none_or(|(mine, _)| mine != session) {
            let look_again = || {
                let sender = self.sender.clone();
                move || {
                    let _ = sender.send(Job::Look);
                    Ok(())
                }
            };
            let (first, second, third) = (look_again(), look_again(), look_again());
            session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| first()))?;
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| second()))?;
            session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| third()))?;
            self.session = Some((session.clone(), name.clone()));
        }
        Ok(())
    }

    fn read(&self) -> Result<Track> {
        let (session, name) = self.session.as_ref().ok_or_else(Error::empty)?;
        let about = session.TryGetMediaPropertiesAsync()?.join()?;
        let title = about.Title()?.to_string_lossy();
        if title.trim().is_empty() {
            return Err(Error::empty());
        }
        let cover = (|| {
            let stream = about.Thumbnail()?.OpenReadAsync()?.join()?;
            let size = stream.Size()?.min(8 << 20) as u32;
            let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
            let read = reader.LoadAsync(size)?.join()?;
            let mut bytes = vec![0; read as usize];
            reader.ReadBytes(&mut bytes)?;
            save_cover(&bytes, name.contains("spotify"))
        })()
        .ok();
        let color = match (&cover, self.now()) {
            (Some(cover), Some(now)) if now.cover.as_ref() == Some(cover) => now.color,
            (Some(cover), _) => cover_color(cover),
            _ => None,
        };
        Ok(Track {
            title,
            artist: about.Artist()?.to_string_lossy(),
            cover,
            is_playing: session.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing,
            color,
            spot: spot(session).unwrap_or(Spot { at: 0, tick: tick(), length: 0 }),
            ..Default::default()
        })
    }

    fn press(&self, button: Button) -> Result<()> {
        let (session, _) = self.session.as_ref().ok_or_else(Error::empty)?;
        match button {
            Button::Back => session.TrySkipPreviousAsync()?,
            Button::Play => session.TryTogglePlayPauseAsync()?,
            Button::Next => session.TrySkipNextAsync()?,
        }
        .join()?;
        Ok(())
    }
}

/// Shows a line a moment before they sing it, so you can sing along.
const EARLY: i32 = 120;

/// Players only say now and then where a song is, and when that was.
fn spot(session: &Session) -> Result<Spot> {
    const TICKS: i64 = 10_000; // in a millisecond
    const DAY: i64 = 24 * 60 * 60 * 1000;
    let line = session.GetTimelineProperties()?;
    let whole = (line.EndTime()?.duration - line.StartTime()?.duration) / TICKS;
    let now = unsafe { GetSystemTimeAsFileTime() };
    let now = (now.dwHighDateTime as i64) << 32 | now.dwLowDateTime as i64;
    let ago = (now - line.LastUpdatedTime()?.universal_time) / TICKS;
    // Some players leave it empty, and then it was in the year 1601.
    let ago = if (0..DAY).contains(&ago) { ago } else { 0 };
    let at = (line.Position()?.duration - line.StartTime()?.duration) / TICKS;
    Ok(Spot { at: at.clamp(0, DAY) as i32, tick: tick() - ago, length: whole.clamp(0, DAY) as i32 })
}

fn cover_color(path: &Path) -> Option<Color> {
    let (main, _) = palette::main_colors(&palette::find(&palette::read(path).ok()?))?;
    Some(palette::shining(main))
}

// ---- Covers ----

pub fn folder() -> PathBuf {
    system::folder(Folder::Local).join("GlowUI").join("covers")
}

/// Makes the cover small, and keeps only the last few.
fn save_cover(bytes: &[u8], is_spotify: bool) -> Result<PathBuf> {
    const KEEP: usize = 4;
    let mut hash = DefaultHasher::new();
    bytes.hash(&mut hash);
    let folder = folder();
    let path = folder.join(format!("{:016x}.png", hash.finish()));
    if path.exists() {
        return Ok(path);
    }
    fs::create_dir_all(&folder)?;
    let mut old: Vec<_> = fs::read_dir(&folder)?.flatten().filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path()))).collect();
    old.sort();
    for (_, path) in old.iter().rev().skip(KEEP - 1) {
        let _ = fs::remove_file(path);
    }
    shrink(bytes, is_spotify, &path)?;
    Ok(path)
}

fn shrink(bytes: &[u8], is_spotify: bool, path: &Path) -> Result<()> {
    const SIZE: u32 = 192;
    const WRITE: u32 = 0x40000000;
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let frame = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        // Spotify gives Windows its cover with a border and its name around it.
        let part = if is_spotify && (w, h) == (300, 300) {
            WICRect { X: 34, Y: 0, Width: 233, Height: 233 }
        } else {
            let side = w.min(h);
            WICRect { X: ((w - side) / 2) as i32, Y: ((h - side) / 2) as i32, Width: side as i32, Height: side as i32 }
        };
        let clipper = wic.CreateBitmapClipper()?;
        clipper.Initialize(&frame, &part)?;
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&clipper, SIZE, SIZE, WICBitmapInterpolationModeFant)?;
        let out = wic.CreateStream()?;
        out.InitializeFromFilename(&HSTRING::from(path.as_os_str()), WRITE)?;
        let encoder = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&out, WICBitmapEncoderNoCache)?;
        let mut picture = None;
        encoder.CreateNewFrame(&mut picture, std::ptr::null_mut())?;
        let picture = picture.ok_or_else(Error::empty)?;
        picture.Initialize(None)?;
        picture.SetSize(SIZE, SIZE)?;
        let mut format = GUID_WICPixelFormat32bppBGRA;
        picture.SetPixelFormat(&mut format)?;
        let converter = wic.CreateFormatConverter()?;
        converter.Initialize(&scaler, &format, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        picture.WriteSource(&converter, std::ptr::null())?;
        picture.Commit()?;
        encoder.Commit()
    }
}
