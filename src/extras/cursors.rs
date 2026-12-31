//! Mouse cursors. GlowUI draws them itself, in your colors, and saves them as normal cursor files. Windows does the
//! rest, so they keep working when GlowUI is closed.

use crate::{
    system::{self, Folder, Value},
    taskbar::look::as_hex,
    ui::paint::*,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, f32::consts::TAU, fs, path::{Path, PathBuf}};
use windows::Win32::UI::WindowsAndMessaging::{SPI_SETCURSORS, SYSTEM_PARAMETERS_INFO_ACTION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};
use windows_numerics::Matrix3x2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CursorSet {
    /// What you had before
    #[default]
    Windows,
    Glow,
    Night,
    Snow,
    Neon,
    Ocean,
    Mint,
    Sunset,
    Gold,
    /// Your own color
    Own,
}

/// The arrow. The others follow how soft it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    #[default]
    Soft,
    /// The one Windows always had
    Classic,
    Dart,
    Slim,
    Wedge,
    Drop,
    /// Made of little squares, like on very old computers
    Pixel,
    /// Points with its middle
    Dot,
}

impl Shape {
    pub const ALL: [(Shape, &str); 8] = [
        (Shape::Soft, "Soft"),
        (Shape::Classic, "Classic"),
        (Shape::Dart, "Dart"),
        (Shape::Slim, "Slim"),
        (Shape::Wedge, "Wedge"),
        (Shape::Drop, "Drop"),
        (Shape::Pixel, "Pixel"),
        (Shape::Dot, "Dot"),
    ];

    /// How it's written, and how much its corners are rounded
    fn path(self) -> (&'static str, f32) {
        match self {
            Shape::Soft => (ROUND_ARROW, 2.8),
            Shape::Classic => (SHARP_ARROW, 0.0),
            Shape::Dart => (DART, 1.2),
            Shape::Slim => (SLIM, 1.4),
            Shape::Wedge => (WEDGE, 1.8),
            Shape::Drop => (DROP, 0.6),
            Shape::Pixel => (PIXELS, 0.0),
            Shape::Dot => (DOT, 0.0),
        }
    }

    fn is_soft(self) -> bool {
        !matches!(self, Shape::Classic | Shape::Pixel)
    }

    /// Where it points, inside a box of 32 by 32
    fn tip(self) -> (f32, f32) {
        if self == Shape::Dot { (16.0, 16.0) } else { (5.0, 3.0) }
    }
}

/// The line around a cursor
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Edge {
    /// White, or black around something bright
    #[default]
    Usual,
    White,
    Dark,
    Own,
    None,
}

impl Edge {
    pub const ALL: [(Edge, &str); 5] = [(Edge::Usual, "Usual"), (Edge::White, "White"), (Edge::Dark, "Dark"), (Edge::Own, "Own"), (Edge::None, "None")];
}

/// The cursors you can draw yourself
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Drawn {
    Arrow,
    Hand,
    Text,
    Busy,
}

impl Drawn {
    pub const ALL: [(Drawn, &str, Kind); 4] =
        [(Drawn::Arrow, "Arrow", Kind::Arrow), (Drawn::Hand, "Hand", Kind::Hand), (Drawn::Text, "Text", Kind::Text), (Drawn::Busy, "Busy", Kind::Wait)];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Cursors {
    pub set: CursorSet,
    #[serde(with = "as_hex")]
    pub color: Color,
    /// The bottom, if you want two
    #[serde(with = "as_hex")]
    pub color2: Color,
    pub has_two: bool,
    pub shape: Shape,
    pub edge: Edge,
    #[serde(with = "as_hex")]
    pub edge_color: Color,
    /// 1 is normal
    pub edge_width: f64,
    /// From 0 to 1
    pub glow: f64,
    pub has_shadow: bool,
    /// In degrees, around where the arrow points
    pub tilt: f64,
    /// 32 is normal
    pub size: f64,
    /// These come instead of the shapes, in your own set.
    pub drawings: BTreeMap<Drawn, Drawing>,

    // Before 0.2.0
    #[serde(skip_serializing)]
    pub is_round: bool,
    #[serde(skip_serializing)]
    pub is_dark_edged: bool,
}

pub const SIZE: (f64, f64) = (12.0, 96.0);
pub const EDGE_WIDTH: (f64, f64) = (0.3, 2.0);
pub const TILT: (f64, f64) = (-40.0, 25.0);

impl Default for Cursors {
    fn default() -> Self {
        Self {
            set: CursorSet::Windows,
            color: rgb(0x2FA8FF),
            color2: rgb(0x8A5BFF),
            has_two: false,
            shape: Shape::Soft,
            edge: Edge::Usual,
            edge_color: rgb(0xFFFFFF),
            edge_width: 1.0,
            glow: 0.0,
            has_shadow: false,
            tilt: 0.0,
            size: 32.0,
            drawings: BTreeMap::new(),
            is_round: true,
            is_dark_edged: false,
        }
    }
}

impl Cursors {
    /// Settings from an older version, and drawings that aren't whole
    pub fn tidy(&mut self) {
        if !std::mem::replace(&mut self.is_round, true) {
            self.shape = Shape::Classic;
        }
        if std::mem::replace(&mut self.is_dark_edged, false) {
            self.edge = Edge::Dark;
        }
        self.drawings.retain(|_, drawing| drawing.is_whole());
    }

    /// Settings you can't see right now don't count.
    pub fn looks_like(&self, other: &Self) -> bool {
        if self.set == CursorSet::Windows || self.set != other.set {
            return self.set == other.set;
        }
        let look = |c: &Self| {
            let own = c.set == CursorSet::Own;
            let edge = if c.edge == Edge::None { 0.0 } else { c.edge_width };
            let shared = (c.shape, c.edge, edge, c.glow, c.has_shadow, c.tilt, c.size);
            (shared, own.then_some(c.colors()), (c.edge == Edge::Own).then_some(c.edge_color))
        };
        look(self) == look(other) && (self.set != CursorSet::Own || self.drawings == other.drawings)
    }

    /// From the top to the bottom
    fn colors(&self) -> (Color, Color) {
        self.set.colors((self.color, if self.has_two { self.color2 } else { self.color }))
    }

    fn drawing(&self, which: Drawn) -> Option<&Drawing> {
        // With an empty one you'd have no cursor at all.
        self.drawings.get(&which).filter(|d| self.set == CursorSet::Own && !d.is_empty())
    }

    fn edge(&self) -> Option<Color> {
        let is_bright = |c: Color| c.r as u32 * 3 + c.g as u32 * 6 + c.b as u32 > 1500;
        match self.edge {
            Edge::None => None,
            Edge::White => Some(white(1.0)),
            Edge::Dark => Some(rgb(0x12121A)),
            Edge::Own => Some(self.edge_color),
            // White needs a dark edge, or you'd lose it on a white page. Black needs a white one.
            Edge::Usual => Some(match self.set {
                CursorSet::Snow | CursorSet::Windows => black(1.0),
                CursorSet::Own if is_bright(self.colors().0) => black(1.0),
                _ => white(1.0),
            }),
        }
    }
}

// ---- Drawings ----

/// A cursor made of squares
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Drawing {
    /// How many squares it's wide and high
    pub side: usize,
    /// The square it points with
    pub point: (usize, usize),
    /// Red, green, blue and how solid it is
    #[serde(with = "as_words")]
    pub squares: Vec<[u8; 4]>,
}

/// Squares are written as "RRGGBBAA", with "x12" behind it if there are twelve of them in a row.
mod as_words {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(squares: &[[u8; 4]], to: S) -> Result<S::Ok, S::Error> {
        let words: Vec<String> = squares
            .chunk_by(|a, b| a == b)
            .map(|same| {
                let color = format!("{:08X}", u32::from_be_bytes(same[0]));
                if same.len() == 1 { color } else { format!("{color}x{}", same.len()) }
            })
            .collect();
        to.serialize_str(&words.join(" "))
    }

    pub fn deserialize<'a, D: Deserializer<'a>>(from: D) -> Result<Vec<[u8; 4]>, D::Error> {
        const MOST: usize = super::Drawing::SIDES[1].pow(2);
        let text = String::deserialize(from)?;
        let mut squares = Vec::new();
        for word in text.split_whitespace() {
            let (color, count) = word.split_once('x').map_or((word, 1), |(color, count)| (color, count.parse().unwrap_or(0)));
            let color = u32::from_str_radix(color, 16).unwrap_or(0).to_be_bytes();
            squares.extend(std::iter::repeat_n(color, count.min(MOST - squares.len().min(MOST))));
        }
        Ok(squares) // if some are missing, `tidy` throws it away
    }
}

impl Drawing {
    pub const SIDES: [usize; 2] = [32, 64];

    pub fn empty(side: usize, point: (f32, f32)) -> Self {
        let place = |v: f32| ((v / BOX * side as f32) as usize).min(side - 1);
        Self { side, point: (place(point.0), place(point.1)), squares: vec![[0; 4]; side * side] }
    }

    fn is_whole(&self) -> bool {
        Self::SIDES.contains(&self.side) && self.squares.len() == self.side * self.side && self.point.0 < self.side && self.point.1 < self.side
    }

    /// The shape you have now, as squares to go on with
    pub fn from_shape(paint: &Painter, cursors: &Cursors, which: Drawn, side: usize) -> Option<Self> {
        let (.., kind) = Drawn::ALL.into_iter().find(|(drawn, ..)| *drawn == which)?;
        let plain = Cursors { drawings: BTreeMap::new(), glow: 0.0, has_shadow: false, ..cursors.clone() };
        let picture = paint.make(side as u32, side as u32, |on| draw(on, rect(0.0, 0.0, side as f32, side as f32), &plain, kind, 0.0)).ok()?;
        let squares = straight(paint.pixels(&picture).ok()?);
        Some(Self { squares, ..Self::empty(side, plain.points_at(kind)) })
    }

    /// Any picture, made small
    pub fn from_file(paint: &Painter, path: &Path) -> Option<Self> {
        const SIDE: usize = Drawing::SIDES[1];
        let picture = paint.read_picture(&fs::read(path).ok()?, 512).ok()?;
        let size = unsafe { picture.GetSize() };
        let zoom = SIDE as f32 / size.width.max(size.height).max(1.0);
        let (w, h) = (size.width * zoom, size.height * zoom);
        let small = paint
            .make(SIDE as u32, SIDE as u32, |on| {
                let place = rect((SIDE as f32 - w) / 2.0, (SIDE as f32 - h) / 2.0, w, h);
                on.cover(&picture, place, 1.0);
            })
            .ok()?;
        let squares = straight(paint.pixels(&small).ok()?);
        // It points with its top left corner, which is the first square with something in it.
        let first = (0..SIDE * SIDE).filter(|&i| squares[i][3] > 128).min_by_key(|&i| i % SIDE + i / SIDE).unwrap_or(0);
        Some(Self { side: SIDE, point: (first % SIDE, first / SIDE), squares })
    }

    pub fn at(&self, x: i32, y: i32) -> Option<[u8; 4]> {
        self.place(x, y).map(|i| self.squares[i])
    }

    fn place(&self, x: i32, y: i32) -> Option<usize> {
        let side = self.side as i32;
        ((0..side).contains(&x) && (0..side).contains(&y)).then_some((y * side + x) as usize)
    }

    pub fn set(&mut self, x: i32, y: i32, color: [u8; 4]) {
        if let Some(i) = self.place(x, y) {
            self.squares[i] = color;
        }
    }

    /// Every square on the way, so a quick stroke has no holes
    pub fn line(&mut self, from: (i32, i32), to: (i32, i32), mut each: impl FnMut(&mut Self, i32, i32)) {
        let count = (to.0 - from.0).abs().max((to.1 - from.1).abs()).max(1);
        for i in 0..=count {
            let at = |a: i32, b: i32| a + ((b - a) as f32 * i as f32 / count as f32).round() as i32;
            each(self, at(from.0, to.0), at(from.1, to.1));
        }
    }

    /// Fills everything with the same color that's connected.
    pub fn fill(&mut self, x: i32, y: i32, color: [u8; 4]) {
        let Some(old) = self.at(x, y).filter(|old| *old != color) else { return };
        let mut next = vec![(x, y)];
        while let Some((x, y)) = next.pop() {
            if self.at(x, y) == Some(old) {
                self.set(x, y, color);
                next.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
            }
        }
    }

    fn is_empty(&self) -> bool {
        self.squares.iter().all(|s| s[3] == 0)
    }

    /// As a picture for the graphics card
    pub fn picture(&self, paint: &Painter) -> Option<Picture> {
        let mixed: Vec<u8> = self.squares.iter().flat_map(|&[r, g, b, a]| [b, g, r].map(|c| (c as u32 * a as u32 / 255) as u8).into_iter().chain([a])).collect();
        paint.picture_from(self.side as u32, self.side as u32, &mixed).ok()
    }
}

/// From what the graphics card has to plain red, green, blue and how solid it is
fn straight(pixels: Vec<u8>) -> Vec<[u8; 4]> {
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[b, g, r, a]| if a == 0 { [0; 4] } else { let part = |c: u8| ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8; [part(r), part(g), part(b), a] })
        .collect()
}

impl CursorSet {
    pub const ALL: [(CursorSet, &str); 10] = [
        (CursorSet::Windows, "Windows"),
        (CursorSet::Glow, "Glow"),
        (CursorSet::Night, "Night"),
        (CursorSet::Snow, "Snow"),
        (CursorSet::Neon, "Neon"),
        (CursorSet::Ocean, "Ocean"),
        (CursorSet::Mint, "Mint"),
        (CursorSet::Sunset, "Sunset"),
        (CursorSet::Gold, "Gold"),
        (CursorSet::Own, "Your own"),
    ];

    /// From the top to the bottom of a cursor
    fn colors(self, own: (Color, Color)) -> (Color, Color) {
        let two = |a, b| (rgb(a), rgb(b));
        match self {
            CursorSet::Windows | CursorSet::Snow => two(0xFFFFFF, 0xFFFFFF),
            CursorSet::Glow => two(0x5CF0FF, 0x4B5BFF),
            CursorSet::Night => two(0x26262E, 0x0C0C10),
            CursorSet::Neon => two(0xFF4FD8, 0x8A2BFF),
            CursorSet::Ocean => two(0x36C5FF, 0x0B5FD9),
            CursorSet::Mint => two(0x9BFFD0, 0x10B981),
            CursorSet::Sunset => two(0xFFC24B, 0xFF3D5A),
            CursorSet::Gold => two(0xFFE9A3, 0xD59A1B),
            CursorSet::Own => own,
        }
    }
}

/// What a cursor means: its name in Windows' settings, and where it points inside a box of 32 by 32.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Arrow,
    Help,
    Working,
    Wait,
    Cross,
    Text,
    Pen,
    No,
    UpDown,
    Sideways,
    Falling,
    Rising,
    Move,
    Up,
    Hand,
}

const KINDS: [(Kind, &str); 17] = [
    (Kind::Arrow, "Arrow"),
    (Kind::Help, "Help"),
    (Kind::Working, "AppStarting"),
    (Kind::Wait, "Wait"),
    (Kind::Cross, "Crosshair"),
    (Kind::Text, "IBeam"),
    (Kind::Pen, "NWPen"),
    (Kind::No, "No"),
    (Kind::UpDown, "SizeNS"),
    (Kind::Sideways, "SizeWE"),
    (Kind::Falling, "SizeNWSE"),
    (Kind::Rising, "SizeNESW"),
    (Kind::Move, "SizeAll"),
    (Kind::Up, "UpArrow"),
    (Kind::Hand, "Hand"),
    (Kind::Hand, "Pin"),
    (Kind::Hand, "Person"),
];

const BOX: f32 = 32.0;
const SHARP_ARROW: &str = "M 5,3 L 5,24 L 10,19.2 L 13.4,26.8 L 17,25.2 L 13.7,17.8 L 20.6,17.6 Z";
const ROUND_ARROW: &str = "M 6,5 L 6.4,23.4 L 11.8,18.2 L 19.4,17.4 Z";
const DART: &str = "M 5,3 L 13,26.5 L 15.6,16.2 L 26,13 Z";
const SLIM: &str = "M 5,3 L 8.6,26 L 12.4,15.8 L 20.4,9.6 Z";
const WEDGE: &str = "M 6,4.5 L 9,24 L 23.5,13.5 Z";
const DROP: &str = "M 5,3 L 18.78,9.21 A 8,8 0 1 1 7.62,17.89 Z";
const DOT: &str = "M 16,8.6 A 7.4,7.4 0 0 1 16,23.4 A 7.4,7.4 0 0 1 16,8.6 Z";
const PIXELS: &str = "M 5,3 L 6.5,3 L 6.5,4.5 L 8,4.5 L 8,6 L 9.5,6 L 9.5,7.5 L 11,7.5 L 11,9 L 12.5,9 L 12.5,10.5 L 14,10.5 L 14,12 L 15.5,12 L 15.5,13.5 L 17,13.5 L 17,15 L 18.5,15 L 18.5,16.5 L 20,16.5 L 20,18 L 21.5,18 L 21.5,19.5 L 15.5,19.5 L 15.5,24 L 17,24 L 17,27 L 14,27 L 14,25.5 L 12.5,25.5 L 12.5,24 L 11,24 L 11,22.5 L 8,22.5 L 8,24 L 6.5,24 L 6.5,25.5 L 5,25.5 Z";
const HAND: &str = "M 11,6 A 2.1,2.1 0 0 1 15.2,6 L 15.2,13 A 1.9,1.9 0 0 1 18.8,13.8 A 1.9,1.9 0 0 1 22.2,15 A 1.8,1.8 0 0 1 25.4,16.4 \
    L 25.4,21 A 8,8 0 0 1 17.6,28.6 L 16.6,28.6 A 7.6,7.6 0 0 1 10.2,25.2 L 5.8,18.8 A 1.9,1.9 0 0 1 8.6,16.2 L 11,18.4 Z";
const TEXT: &str = "M 11,4 H 21 V 6 H 17 V 26 H 21 V 28 H 11 V 26 H 15 V 6 H 11 Z";
const CROSS: &str = "M 15,4 H 17 V 15 H 28 V 17 H 17 V 28 H 15 V 17 H 4 V 15 H 15 Z";
const PEN: &str = "M 4,28 L 6,20.6 L 21.4,5.2 L 26.8,10.6 L 11.4,26 Z";
const BOTH_WAYS: &str = "M 3,16 L 9,10 V 14.6 H 23 V 10 L 29,16 L 23,22 V 17.4 H 9 V 22 Z";
const ALL_WAYS: &str = "M 16,3 L 20.6,8 H 17.4 V 14.6 H 24 V 11.4 L 29,16 L 24,20.6 V 17.4 H 17.4 V 24 H 20.6 L 16,29 L 11.4,24 H 14.6 V 17.4 H 8 V 20.6 L 3,16 L 8,11.4 V 14.6 H 14.6 V 8 H 11.4 Z";
const UP: &str = "M 16,4 L 23,12 H 18 V 28 H 14 V 12 H 9 Z";

impl Cursors {
    /// Where one of them points, inside a box of 32 by 32
    pub fn points_at(&self, kind: Kind) -> (f32, f32) {
        let drawing = |which: Drawn| {
            let drawing = self.drawing(which)?;
            let place = |v: usize| (v as f32 + 0.5) / drawing.side as f32 * BOX;
            Some((place(drawing.point.0), place(drawing.point.1)))
        };
        match kind {
            Kind::Arrow | Kind::Help | Kind::Working => drawing(Drawn::Arrow).unwrap_or(self.shape.tip()),
            Kind::Hand => drawing(Drawn::Hand).unwrap_or((13.0, 4.0)),
            Kind::Text => drawing(Drawn::Text).unwrap_or((16.0, 16.0)),
            Kind::Pen => (4.0, 28.0),
            Kind::Up => (16.0, 4.0),
            _ => (16.0, 16.0),
        }
    }
}

impl Kind {
    fn moves(self) -> bool {
        matches!(self, Kind::Working | Kind::Wait)
    }
}

/// Draws one cursor into a square. `turn` goes from 0 to 1, for the ones that move.
pub fn draw(paint: &Painter, area: Rect, cursors: &Cursors, kind: Kind, turn: f32) {
    /// How far the light reaches
    const RINGS: i32 = 7;
    let zoom = area.w / BOX;
    let (top, bottom) = cursors.colors();
    let edge = cursors.edge();
    let thick = 2.6 * cursors.edge_width as f32;
    let glow = cursors.glow as f32;
    let is_soft = cursors.shape.is_soft();
    let ink = Ink::Line { stops: vec![(0.0, top), (1.0, bottom)], from: (0.0, 2.0), to: (0.0, 28.0) };
    let round = if is_soft { 2.2 } else { 0.0 };
    // `around` stays in its place while the rest turns.
    let turned = |path: &'static str, angle: f32, around: (f32, f32), round: f32| {
        let (sin, cos) = angle.to_radians().sin_cos();
        let (px, py) = around;
        let turned = Matrix3x2 {
            m11: cos * zoom,
            m12: sin * zoom,
            m21: -sin * zoom,
            m22: cos * zoom,
            m31: area.x + px * zoom - px * zoom * cos + py * zoom * sin,
            m32: area.y + py * zoom - px * zoom * sin - py * zoom * cos,
        };
        let outer = round + if edge.is_some() { thick } else { 0.0 };
        if cursors.has_shadow {
            let lower = Matrix3x2 { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: 0.7 * zoom, m32: 1.3 * zoom };
            paint.moved(lower, || {
                paint.moved(turned, || (0..4).for_each(|i| paint.shape_line(path, outer + i as f32 * 1.1, black(0.11))));
            });
        }
        paint.moved(turned, || {
            if glow > 0.0 {
                (1..=RINGS).for_each(|i| paint.shape_line(path, outer + i as f32 * 1.35, top.with(0.17 * glow)));
            }
            if let Some(edge) = edge {
                paint.shape_line(path, outer, edge);
            }
            if round > 0.0 {
                paint.shape_line(path, round, ink.clone());
            }
            paint.shape(path, 0.0, 0.0, 1.0, ink.clone());
        });
    };
    let shape = |path: &'static str, angle: f32, round: f32| turned(path, angle, (16.0, 16.0), round);
    let at = |x: f32, y: f32| (area.x + x * zoom, area.y + y * zoom);
    let busy = |x: f32, y: f32, size: f32| {
        let (cx, cy) = at(x, y);
        if glow > 0.0 {
            (1..=RINGS).for_each(|i| paint.ring(cx, cy, (size + i as f32) * zoom, (3.2 + i as f32 * 2.0) * zoom, top.with(0.12 * glow)));
        }
        if let Some(edge) = edge {
            let more = 1.8 * cursors.edge_width as f32;
            paint.ring(cx, cy, (size + more * 0.9) * zoom, (3.2 + more) * zoom, edge);
        }
        paint.ring(cx, cy, size * zoom, 3.2 * zoom, top.with(0.35));
        let far = (size / 2.0 - 1.6) * zoom;
        let arc: Vec<_> = (0..=14).map(|i| (turn + i as f32 / 14.0 * 0.3) * TAU).map(|a| (cx + a.cos() * far, cy + a.sin() * far)).collect();
        paint.line(&arc, 3.2 * zoom, bottom);
    };
    // Yours comes first, if you drew one.
    let drawing = |which: Drawn, turn: f32| {
        let Some(picture) = cursors.drawing(which).and_then(|d| paint.keep(("drawing", which as u8, &d.squares), || d.picture(paint).ok_or_else(windows::core::Error::empty))) else { return false };
        if cursors.has_shadow {
            paint.light_of(&picture, area.shift(0.7 * zoom, 1.3 * zoom), black(0.55), 1.2 * zoom);
        }
        if glow > 0.0 {
            paint.light_of(&picture, area, top.with(glow), 2.6 * zoom);
        }
        paint.turned(turn * 360.0, 1.0, (area.x + area.w / 2.0, area.middle()), || {
            let real = (area.w * paint.scale / picture_side(&picture)).fract().abs();
            // Squares stay sharp when each one gets the same number of pixels.
            if real < 0.01 && turn == 0.0 { paint.sharp_picture(&picture, area) } else { paint.cover(&picture, area, 1.0) }
        });
        true
    };
    let arrow = || {
        if !drawing(Drawn::Arrow, 0.0) {
            let (path, round) = cursors.shape.path();
            turned(path, cursors.tilt as f32, cursors.shape.tip(), round);
        }
    };
    match kind {
        Kind::Arrow => arrow(),
        Kind::Help => {
            arrow();
            let (x, y) = at(24.0, 11.0);
            let back = edge.unwrap_or(white(1.0));
            paint.dot(x, y, 13.0 * zoom, back);
            paint.text("?", rect(x - 6.0 * zoom, y - 7.0 * zoom, 12.0 * zoom, 14.0 * zoom), Font::semibold(10.5 * zoom), Align::Center, if back.r > 128 { bottom } else { white(1.0) });
        }
        Kind::Working => {
            arrow();
            busy(24.0, 22.0, 11.0);
        }
        Kind::Wait if drawing(Drawn::Busy, turn) => {}
        Kind::Wait => busy(16.0, 16.0, 22.0),
        Kind::Cross => shape(CROSS, 0.0, 0.0),
        Kind::Text if drawing(Drawn::Text, 0.0) => {}
        Kind::Text => shape(TEXT, 0.0, 0.0),
        Kind::Pen => shape(PEN, 0.0, round * 0.5),
        Kind::No => {
            let (x, y) = at(16.0, 16.0);
            let far = 7.4 * zoom;
            for (thick, ink) in [(3.6 + 2.8 * cursors.edge_width as f32, edge), (3.6, Some(bottom))] {
                let Some(ink) = ink else { continue };
                paint.ring(x, y, (21.0 + (thick - 3.6)) * zoom, thick * zoom, ink);
                paint.line(&[(x - far * 0.8, y - far * 0.8), (x + far * 0.8, y + far * 0.8)], thick * zoom, ink);
            }
            paint.ring(x, y, 21.0 * zoom, 3.6 * zoom, bottom);
        }
        Kind::UpDown => shape(BOTH_WAYS, 90.0, round * 0.5),
        Kind::Sideways => shape(BOTH_WAYS, 0.0, round * 0.5),
        Kind::Falling => shape(BOTH_WAYS, 45.0, round * 0.5),
        Kind::Rising => shape(BOTH_WAYS, -45.0, round * 0.5),
        Kind::Move => shape(ALL_WAYS, 0.0, round * 0.4),
        Kind::Up => shape(UP, 0.0, round * 0.5),
        Kind::Hand if drawing(Drawn::Hand, 0.0) => {}
        Kind::Hand => shape(HAND, 0.0, if is_soft { 0.8 } else { 0.0 }),
    }
}

fn picture_side(picture: &Picture) -> f32 {
    unsafe { picture.GetSize() }.width.max(1.0)
}

// ---- Cursor files ----

/// Every size Windows may ask for: a normal screen, and ones set to 125% up to 400%
const SIZES: [u32; 6] = [32, 40, 48, 64, 96, 128];

/// Windows only knows sizes in steps of 16, and nothing under 32. So a cursor in between is drawn a bit smaller inside
/// its picture. This gives the size for Windows, and how much of the picture is used.
fn fit(size: f64) -> (u32, f32) {
    const STEP: f64 = 16.0;
    let size = size.clamp(SIZE.0, SIZE.1);
    let whole = ((size / STEP).ceil() * STEP).max(BOX as f64);
    (whole as u32, (size / whole) as f32)
}

/// A cursor with one picture in every size.
fn file(paint: &Painter, cursors: &Cursors, kind: Kind, turn: f32) -> windows::core::Result<Vec<u8>> {
    let mut pictures = Vec::new();
    let part = fit(cursors.size).1;
    for size in SIZES {
        let wide = size as f32 * part;
        let picture = paint.make(size, size, |on| draw(on, rect(0.0, 0.0, wide, wide), cursors, kind, turn))?;
        let mut pixels = paint.pixels(&picture)?;
        // Cursor files want the colors without the see-through part mixed in.
        for p in pixels.as_chunks_mut::<4>().0 {
            let a = p[3] as u32;
            if a != 0 {
                (0..3).for_each(|i| p[i] = ((p[i] as u32 * 255 + a / 2) / a).min(255) as u8);
            }
        }
        pictures.push((size, pixels));
    }
    let (x, y) = cursors.points_at(kind);
    Ok(cur(&pictures, (x * part, y * part)))
}

fn cur(pictures: &[(u32, Vec<u8>)], (x, y): (f32, f32)) -> Vec<u8> {
    const HEADER: usize = 40;
    let mut out = Vec::new();
    let mut put = |bytes: &[u8]| out.extend_from_slice(bytes);
    let mask = |size: u32| (size.div_ceil(32) * 4 * size) as usize;
    put(&[0, 0, 2, 0]);
    put(&(pictures.len() as u16).to_le_bytes());
    let mut at = 6 + 16 * pictures.len();
    for (size, pixels) in pictures {
        let length = HEADER + pixels.len() + mask(*size);
        let place = |v: f32| ((v / BOX * *size as f32) as u16).to_le_bytes();
        put(&[*size as u8, *size as u8, 0, 0]);
        put(&place(x));
        put(&place(y));
        put(&(length as u32).to_le_bytes());
        put(&(at as u32).to_le_bytes());
        at += length;
    }
    for (size, pixels) in pictures {
        put(&(HEADER as u32).to_le_bytes());
        put(&size.to_le_bytes());
        put(&(size * 2).to_le_bytes()); // the picture and its mask
        put(&[1, 0, 32, 0]);
        put(&[0; 24]);
        for row in pixels.chunks((*size * 4) as usize).rev() {
            put(row);
        }
        put(&vec![0; mask(*size)]);
    }
    out
}

/// Several cursors after each other, for the ones that move.
fn ani(frames: &[Vec<u8>]) -> Vec<u8> {
    const SIXTIETHS: u32 = 3;
    const ARE_ICONS: u32 = 1;
    let part = |name: &[u8; 4], content: &[u8]| {
        let mut out = name.to_vec();
        out.extend((content.len() as u32).to_le_bytes());
        out.extend(content);
        if content.len() % 2 == 1 {
            out.push(0);
        }
        out
    };
    let count = frames.len() as u32;
    let about: Vec<u8> = [36, count, count, 0, 0, 0, 0, SIXTIETHS, ARE_ICONS].iter().flat_map(|n: &u32| n.to_le_bytes()).collect();
    let mut list = b"fram".to_vec();
    frames.iter().for_each(|frame| list.extend(part(b"icon", frame)));
    let mut all = b"ACON".to_vec();
    all.extend(part(b"anih", &about));
    all.extend(part(b"LIST", &list));
    part(b"RIFF", &all)
}

// ---- Windows' settings ----

/// What was there before GlowUI, so it can come back. Nothing for something that wasn't set.
pub type Before = BTreeMap<String, Option<String>>;

const KEY: &str = if cfg!(feature = "film") { r"Software\GlowUITest\Cursors" } else { r"Control Panel\Cursors" };
const BASE_SIZE: &str = "CursorBaseSize";

fn folder() -> PathBuf {
    system::folder(Folder::Local).join("GlowUI").join("cursors")
}

fn look_up() -> Before {
    let names = KINDS.iter().map(|(_, name)| *name).chain([""]);
    let mut all: Before = names
        .map(|name| {
            let value = match system::read(KEY, name) {
                Some(Value::Text(text)) => Some(text),
                _ => None,
            };
            (name.to_string(), value)
        })
        .collect();
    let size = match system::read(KEY, BASE_SIZE) {
        Some(Value::Number(size)) => Some(size.to_string()),
        _ => None,
    };
    all.insert(BASE_SIZE.into(), size);
    all
}

impl Cursors {
    /// Makes the files and tells Windows about them. `before` is filled in the first time.
    pub fn apply(&self, before: &mut Option<Before>) {
        if self.set == CursorSet::Windows {
            if let Some(before) = before.take() {
                restore(&before);
            }
            return;
        }
        let made = Gpu::new().and_then(|gpu| Painter::new(gpu, 1.0)).and_then(|paint| self.write_files(&paint));
        let Ok(files) = made else { return };
        if before.is_none() {
            *before = Some(look_up());
        }
        for (name, path) in files {
            system::write(KEY, name, Value::Text(path.display().to_string()));
        }
        system::write(KEY, "", Value::Text("GlowUI".into()));
        let (size, _) = fit(self.size);
        system::write(KEY, BASE_SIZE, Value::Number(size));
        tell_windows(size);
    }

    fn write_files(&self, paint: &Painter) -> windows::core::Result<Vec<(&'static str, PathBuf)>> {
        const FRAMES: usize = 20;
        let folder = folder();
        let _ = fs::create_dir_all(&folder);
        let mut files = Vec::new();
        for (kind, name) in KINDS {
            let (path, bytes) = if kind.moves() {
                let frames: Result<Vec<_>, _> = (0..FRAMES).map(|i| file(paint, self, kind, i as f32 / FRAMES as f32)).collect();
                (folder.join(format!("{name}.ani")), ani(&frames?))
            } else {
                (folder.join(format!("{name}.cur")), file(paint, self, kind, 0.0)?)
            };
            fs::write(&path, bytes)?;
            files.push((name, path));
        }
        Ok(files)
    }
}

pub fn restore(before: &Before) {
    let mut size = 32;
    for (name, value) in before {
        match value {
            Some(value) if name == BASE_SIZE => {
                size = value.parse().unwrap_or(32);
                system::write(KEY, name, Value::Number(size));
            }
            Some(value) => system::write(KEY, name, Value::Text(value.clone())),
            None => system::remove(KEY, name),
        }
    }
    tell_windows(size);
    let _ = fs::remove_dir_all(folder());
}

fn tell_windows(size: u32) {
    if cfg!(feature = "film") {
        return;
    }
    const SET_SIZE: SYSTEM_PARAMETERS_INFO_ACTION = SYSTEM_PARAMETERS_INFO_ACTION(0x2029);
    const TELL_EVERYONE: SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(3);
    unsafe {
        let _ = SystemParametersInfoW(SET_SIZE, 0, Some(size as usize as _), TELL_EVERYONE);
        let _ = SystemParametersInfoW(SPI_SETCURSORS, 0, None, TELL_EVERYONE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_size_fits_in_one_windows_knows() {
        for (wanted, whole) in [(12.0, 32), (24.0, 32), (32.0, 32), (34.0, 48), (48.0, 48), (96.0, 96), (500.0, 96), (0.0, 32)] {
            let (size, part) = fit(wanted);
            assert_eq!(size, whole);
            assert!((size as f64 * part as f64 - wanted.clamp(SIZE.0, SIZE.1)).abs() < 0.001 && part <= 1.0);
        }
    }

    #[test]
    fn drawings_survive_being_saved() {
        let mut drawing = Drawing::empty(32, (5.0, 3.0));
        assert_eq!(drawing.point, (5, 3));
        drawing.line((2, 2), (9, 5), |d, x, y| d.set(x, y, [255, 0, 128, 255]));
        drawing.set(40, 2, [1; 4]); // outside, so nothing happens
        let text = serde_json::to_string(&drawing).unwrap();
        assert!(text.len() < 700, "{text}");
        assert_eq!(serde_json::from_str::<Drawing>(&text).unwrap(), drawing);
        let broken: Drawing = serde_json::from_str(r#"{"Side":32,"Point":[0,0],"Squares":"FF00FF"}"#).unwrap();
        assert!(!broken.is_whole());
    }

    #[test]
    fn filling_stops_at_other_colors() {
        const RED: [u8; 4] = [255, 0, 0, 255];
        let mut drawing = Drawing::empty(32, (0.0, 0.0));
        drawing.line((10, 0), (10, 31), |d, x, y| d.set(x, y, RED));
        drawing.fill(3, 3, [0, 0, 255, 255]);
        assert_eq!((drawing.at(9, 31), drawing.at(10, 5), drawing.at(11, 5)), (Some([0, 0, 255, 255]), Some(RED), Some([0; 4])));
    }

    #[test]
    fn old_settings_keep_their_look() {
        let mut old: Cursors = serde_json::from_str(r##"{"Set":"Glow","Color":"#2FA8FF","IsRound":false,"IsDarkEdged":true,"Size":48}"##).unwrap();
        old.tidy();
        assert_eq!((old.shape, old.edge, old.size), (Shape::Classic, Edge::Dark, 48.0));
        let same: Cursors = serde_json::from_str(&serde_json::to_string(&old).unwrap()).unwrap();
        assert!(same.looks_like(&old) && same == old);
    }

    #[test]
    fn files_have_the_right_parts() {
        let pictures = [(32, vec![7; 32 * 32 * 4]), (48, vec![9; 48 * 48 * 4])];
        let file = cur(&pictures, (16.0, 8.0));
        assert_eq!(&file[..6], [0, 0, 2, 0, 2, 0]);
        assert_eq!((file[10], file[12]), (16, 8));
        assert_eq!((file[26], file[28]), (24, 12));
        let first = 6 + 32;
        assert_eq!(u32::from_le_bytes(file[18..22].try_into().unwrap()) as usize, first);
        assert_eq!(file.len(), first + 2 * 40 + 32 * 32 * 4 + 48 * 48 * 4 + 32 * 4 + 48 * 8);
        let moving = ani(&[file.clone(), file.clone()]);
        assert_eq!(u32::from_le_bytes(moving[4..8].try_into().unwrap()) as usize, moving.len() - 8);
        assert_eq!(&moving[8..16], b"ACONanih");
    }
}
