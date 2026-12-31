//! The only part of GlowUI that goes online. It's used for lyrics and the weather, and both are off until you switch
//! them on. Lyrics send the name of the song and its artist, the weather sends the name of your town. Nothing else.

use serde::Deserialize;
use windows::{Foundation::Uri, Web::Http::{Filters::HttpBaseProtocolFilter, HttpClient}, core::*};

/// Asks for a page and waits for it, so never call this on the thread with the windows.
fn get(address: &str) -> Result<String> {
    // Windows can't unpack what the weather comes in, and the answers are short anyway.
    let filter = HttpBaseProtocolFilter::new()?;
    filter.SetAutomaticDecompression(false)?;
    let client = HttpClient::Create(&filter)?;
    Ok(client.GetStringAsync(&Uri::CreateUri(&HSTRING::from(address))?)?.join()?.to_string_lossy())
}

/// The way to write any words in an address.
fn quote(words: &str) -> String {
    words.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

// ---- Lyrics ----

/// One line of a song, with when they start to sing it and how long that takes, in milliseconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Verse {
    pub at: i32,
    pub length: i32,
    pub text: String,
}

/// Lyrics are written as "[01:23.45] some words".
pub fn read_lyrics(text: &str) -> Vec<Verse> {
    let time = |tag: &str| -> Option<i32> {
        let (minutes, seconds) = tag.split_once(':')?;
        Some((minutes.trim().parse::<f64>().ok()? * 60_000.0 + seconds.trim().parse::<f64>().ok()? * 1000.0) as i32)
    };
    let mut verses: Vec<Verse> = Vec::new();
    for line in text.lines() {
        let (mut rest, mut times) = (line.trim(), Vec::new());
        // The same words can be there for more than one moment.
        while let Some((tag, more)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let Some(at) = time(tag) else { break };
            times.push(at);
            rest = more.trim();
        }
        verses.extend(times.into_iter().map(|at| Verse { at, length: 0, text: rest.to_string() }));
    }
    verses.sort_by_key(|v| v.at);
    // They don't always sing until the next line starts.
    for i in 0..verses.len() {
        let next = verses.get(i + 1).map_or(i32::MAX, |v| v.at);
        let usual = (verses[i].text.chars().count() as i32 * 105).max(1100);
        verses[i].length = usual.min(next.saturating_sub(verses[i].at));
    }
    verses
}

/// "Song (feat. Someone) - Remastered 2011" is just "Song" in a list of lyrics.
pub fn plain_title(title: &str) -> String {
    let mut out = String::new();
    let mut deep = 0;
    for c in title.chars() {
        match c {
            '(' | '[' => deep += 1,
            ')' | ']' => deep = (deep - 1).max(0),
            _ if deep == 0 => out.push(c),
            _ => {}
        }
    }
    let out = out.split(" - ").next().unwrap_or_default().split(" feat").next().unwrap_or_default().trim().to_string();
    if out.is_empty() { title.trim().to_string() } else { out }
}

/// Looks for the lyrics of a song at lrclib.net, where people share them. `length` is in milliseconds, or 0.
pub fn lyrics(title: &str, artist: &str, length: i32) -> Option<Vec<Verse>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Hit {
        #[serde(default)]
        duration: f64,
        #[serde(default)]
        synced_lyrics: Option<String>,
    }
    let search = |what: &str| -> Option<Vec<Verse>> {
        let hits: Vec<Hit> = serde_json::from_str(&get(&format!("https://lrclib.net/api/search?{what}")).ok()?).ok()?;
        let off = |hit: &Hit| if length == 0 { 0.0 } else { (hit.duration - length as f64 / 1000.0).abs() };
        // Another version of the song has other moments, and then the words would be wrong all the time.
        let good = hits.iter().filter(|hit| hit.synced_lyrics.as_ref().is_some_and(|l| !l.is_empty()) && off(hit) < 6.0);
        let best = good.min_by(|a, b| off(a).total_cmp(&off(b)))?;
        Some(read_lyrics(best.synced_lyrics.as_ref()?)).filter(|verses| !verses.is_empty())
    };
    let plain = plain_title(title);
    let first = artist.split([',', ';', '&']).next().unwrap_or(artist).trim();
    let ask = |title: &str, artist: &str| search(&format!("track_name={}&artist_name={}", quote(title), quote(artist)));
    ask(&plain, first).or_else(|| {
        // Videos are often called "Artist - Song (Official Video)".
        let (singer, song) = title.split_once(" - ")?;
        ask(&plain_title(song), singer.trim())
    })
}

// ---- Weather ----

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Day {
    /// 0 is Monday
    pub weekday: usize,
    pub sky: Sky,
    pub least: f64,
    pub most: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Weather {
    pub town: String,
    pub now: f64,
    pub sky: Sky,
    pub is_day: bool,
    /// Today and the days after it
    pub days: Vec<Day>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sky {
    #[default]
    Clear,
    FewClouds,
    Clouds,
    Fog,
    Rain,
    Snow,
    Storm,
}

impl Sky {
    /// Weather stations all over the world use the same numbers.
    fn from_number(number: i32) -> Self {
        match number {
            0 => Sky::Clear,
            1 | 2 => Sky::FewClouds,
            3 => Sky::Clouds,
            45 | 48 => Sky::Fog,
            71..=77 | 85 | 86 => Sky::Snow,
            95.. => Sky::Storm,
            _ => Sky::Rain,
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            Sky::Clear => "Clear",
            Sky::FewClouds => "A few clouds",
            Sky::Clouds => "Cloudy",
            Sky::Fog => "Foggy",
            Sky::Rain => "Rain",
            Sky::Snow => "Snow",
            Sky::Storm => "Thunderstorm",
        }
    }
}

/// Asks open-meteo.com for the weather in a town. Temperatures are in Celsius.
pub fn weather(town: &str) -> Option<Weather> {
    #[derive(Deserialize)]
    struct Places {
        #[serde(default)]
        results: Vec<Place>,
    }
    #[derive(Deserialize)]
    struct Place {
        name: String,
        latitude: f64,
        longitude: f64,
    }
    #[derive(Deserialize)]
    struct Answer {
        current: Now,
        daily: Daily,
    }
    #[derive(Deserialize)]
    struct Now {
        temperature_2m: f64,
        weather_code: i32,
        is_day: i32,
    }
    #[derive(Deserialize)]
    struct Daily {
        time: Vec<String>,
        weather_code: Vec<i32>,
        temperature_2m_max: Vec<f64>,
        temperature_2m_min: Vec<f64>,
    }
    let places: Places = serde_json::from_str(&get(&format!("https://geocoding-api.open-meteo.com/v1/search?count=1&name={}", quote(town.trim()))).ok()?).ok()?;
    let place = places.results.into_iter().next()?;
    let what = "current=temperature_2m,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=5";
    // Two numbers behind the dot is your town, not your street.
    let address = format!("https://api.open-meteo.com/v1/forecast?latitude={:.2}&longitude={:.2}&{what}", place.latitude, place.longitude);
    let answer: Answer = serde_json::from_str(&get(&address).ok()?).ok()?;
    let daily = answer.daily;
    let days = (0..daily.time.len()).filter_map(|i| {
        Some(Day {
            weekday: weekday(&daily.time[i])?,
            sky: Sky::from_number(*daily.weather_code.get(i)?),
            least: *daily.temperature_2m_min.get(i)?,
            most: *daily.temperature_2m_max.get(i)?,
        })
    });
    Some(Weather {
        town: place.name,
        now: answer.current.temperature_2m,
        sky: Sky::from_number(answer.current.weather_code),
        is_day: answer.current.is_day != 0,
        days: days.collect(),
    })
}

/// The weekday of a date like 2026-12-31, with Monday as 0.
pub fn weekday(date: &str) -> Option<usize> {
    const STEPS: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let mut parts = date.split('-').map(|p| p.parse::<i32>());
    let (year, month, day) = (parts.next()?.ok()?, parts.next()?.ok()?, parts.next()?.ok()?);
    let year = if month < 3 { year - 1 } else { year };
    let sunday_is_0 = (year + year / 4 - year / 100 + year / 400 + STEPS.get(month as usize - 1)? + day).rem_euclid(7);
    Some((sunday_is_0 as usize + 6) % 7)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lyrics() {
        let verses = read_lyrics("[ar:Someone]\n[00:12.50] First words\n\n[01:02.00][00:20.00]Again and again\n[00:13.00]\nnothing here");
        let shown: Vec<_> = verses.iter().map(|v| (v.at, v.text.as_str())).collect();
        assert_eq!(shown, [(12500, "First words"), (13000, ""), (20000, "Again and again"), (62000, "Again and again")]);
        assert_eq!(verses[0].length, 500);
        assert_eq!(verses[2].length, 15 * 105);
    }

    #[test]
    fn titles_lose_what_is_not_the_title() {
        for (title, plain) in [("Song (feat. Someone) - Remastered 2011", "Song"), ("Song", "Song"), ("(Intro)", "(Intro)"), ("A [Live] song feat. B", "A  song")] {
            assert_eq!(plain_title(title), plain);
        }
        assert_eq!(quote("a b&c/é"), "a%20b%26c%2F%C3%A9");
    }

    #[test]
    fn knows_the_days_of_the_week() {
        assert_eq!(weekday("2026-12-31"), Some(3)); // Thursday
        assert_eq!(weekday("2027-02-01"), Some(0));
        assert_eq!(weekday("nonsense"), None);
    }

    /// Goes online, so it only runs when you ask for it: cargo test online -- --ignored
    #[test]
    #[ignore]
    fn finds_lyrics_and_weather() {
        let verses = lyrics("Bohemian Rhapsody - Remastered 2011", "Queen", 354_000).expect("no lyrics");
        assert!(verses.len() > 20);
        let weather = weather("London").expect("no weather");
        assert_eq!((weather.town.as_str(), weather.days.len()), ("London", 5));
        println!("{} verses, {:?}", verses.len(), weather);
    }
}
