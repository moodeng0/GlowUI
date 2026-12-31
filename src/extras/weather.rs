//! Keeps the weather for your town. It only asks for it while the widget is on your desktop.

use super::online::{self, Weather};
use std::{
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

const HALF_AN_HOUR: Duration = Duration::from_secs(30 * 60);
/// When there was no answer
const SOON: Duration = Duration::from_secs(90);

#[derive(Clone, Debug, PartialEq)]
pub enum Report {
    NoTown,
    Asking,
    /// No internet, or a town that doesn't exist
    Nothing,
    Here(Weather),
}

#[derive(Default)]
struct Known {
    town: String,
    weather: Option<Weather>,
    asked: Option<Instant>,
    is_asking: bool,
}

pub struct Station {
    known: Arc<Mutex<Known>>,
    tell: Arc<dyn Fn() + Send + Sync>,
}

impl Station {
    /// `tell` runs on another thread, when there's new weather.
    pub fn new(tell: impl Fn() + Send + Sync + 'static) -> Self {
        Self { known: Arc::default(), tell: Arc::new(tell) }
    }

    /// One where the weather is always the same.
    #[cfg(feature = "film")]
    pub fn pretend() -> Self {
        let station = Self::new(|| {});
        if let Ok(mut known) = station.known.lock() {
            *known = Known { town: "*".into(), weather: Some(sample("Harbor Town")), asked: Some(Instant::now()), is_asking: false };
        }
        station
    }

    pub fn now(&self, town: &str) -> Report {
        let town = town.trim();
        if town.is_empty() {
            return Report::NoTown;
        }
        let mut known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        if known.town != town && known.town != "*" {
            *known = Known { town: town.to_string(), ..Default::default() };
        }
        let old = if known.weather.is_some() { HALF_AN_HOUR } else { SOON };
        if !known.is_asking && known.asked.is_none_or(|at| at.elapsed() > old) {
            known.is_asking = true;
            self.ask(town.to_string());
        }
        match &known.weather {
            Some(weather) => Report::Here(weather.clone()),
            None if known.is_asking => Report::Asking,
            None => Report::Nothing,
        }
    }

    fn ask(&self, town: String) {
        let (shared, tell) = (self.known.clone(), self.tell.clone());
        let _ = thread::Builder::new().name("weather".into()).spawn(move || {
            unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
            let found = online::weather(&town);
            let mut known = shared.lock().unwrap_or_else(|e| e.into_inner());
            // You may have picked another town in the meantime.
            if known.town == town {
                (known.is_asking, known.asked) = (false, Some(Instant::now()));
                // Old weather is better than none while the internet is gone.
                known.weather = found.or(known.weather.take());
            }
            drop(known);
            tell();
        });
    }
}

/// For the pictures, so they don't have to go online.
pub fn sample(town: &str) -> Weather {
    use online::{Day, Sky};
    let today = crate::system::time::weekday();
    let day = |i: usize, sky, least, most| Day { weekday: (today + i) % 7, sky, least, most };
    let days = vec![day(0, Sky::FewClouds, 9.0, 18.0), day(1, Sky::Clear, 11.0, 21.0), day(2, Sky::Rain, 10.0, 16.0), day(3, Sky::Clouds, 8.0, 15.0), day(4, Sky::Clear, 9.0, 19.0)];
    Weather { town: town.into(), now: 17.0, sky: Sky::FewClouds, is_day: true, days }
}
