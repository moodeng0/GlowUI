//! Draws shapes, words and pictures with Direct2D, the graphics part of Windows.
//! Sizes are in "design" pixels: on a screen set to 150% each one is one and a half real pixels.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
};
use windows::{
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::*,
            Direct3D11::*,
            DirectWrite::*,
            Dxgi::{Common::*, *},
            Imaging::*,
        },
        System::Com::*,
    },
    core::*,
};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn middle(&self) -> f32 {
        self.y + self.h / 2.0
    }
    /// Smaller on every side. Less than zero makes it bigger.
    pub fn inset(&self, by: f32) -> Self {
        self.inset_by(by, by)
    }
    pub fn inset_by(&self, x: f32, y: f32) -> Self {
        rect(self.x + x, self.y + y, (self.w - 2.0 * x).max(0.0), (self.h - 2.0 * y).max(0.0))
    }
    pub fn shift(&self, x: f32, y: f32) -> Self {
        rect(self.x + x, self.y + y, self.w, self.h)
    }
    pub fn has(&self, (x, y): (f32, f32)) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn overlap(&self, other: &Rect) -> Self {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        rect(x, y, (self.right().min(other.right()) - x).max(0.0), (self.bottom().min(other.bottom()) - y).max(0.0))
    }
    pub fn native(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.right(), bottom: self.bottom() }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: f32,
}

/// For example `rgb(0x1FD49A)`.
pub const fn rgb(value: u32) -> Color {
    Color { r: (value >> 16) as u8, g: (value >> 8) as u8, b: value as u8, a: 1.0 }
}

pub const fn white(a: f32) -> Color {
    Color { r: 255, g: 255, b: 255, a }
}

pub const fn black(a: f32) -> Color {
    Color { r: 0, g: 0, b: 0, a }
}

impl Color {
    pub const fn with(self, a: f32) -> Self {
        Self { a, ..self }
    }
    fn native(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F { r: self.r as f32 / 255.0, g: self.g as f32 / 255.0, b: self.b as f32 / 255.0, a: self.a }
    }
}

/// What to fill something with.
#[derive(Clone, Debug)]
pub enum Ink {
    Flat(Color),
    /// Colors along a line, from one point to another
    Line { stops: Vec<(f32, Color)>, from: (f32, f32), to: (f32, f32) },
    /// Colors from the middle outward
    Round { stops: Vec<(f32, Color)>, middle: (f32, f32), size: (f32, f32) },
}

impl From<Color> for Ink {
    fn from(color: Color) -> Self {
        Ink::Flat(color)
    }
}

impl Ink {
    pub fn down(within: Rect, stops: &[(f32, Color)]) -> Self {
        Ink::Line { stops: stops.to_vec(), from: (within.x, within.y), to: (within.x, within.bottom()) }
    }
    pub fn across(within: Rect, stops: &[(f32, Color)]) -> Self {
        Ink::Line { stops: stops.to_vec(), from: (within.x, within.y), to: (within.right(), within.y) }
    }
    pub fn corner_to_corner(within: Rect, stops: &[(f32, Color)]) -> Self {
        Ink::Line { stops: stops.to_vec(), from: (within.x, within.y), to: (within.right(), within.bottom()) }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Letters {
    Text,
    Icons,
    /// One of the fonts for clocks, see notes.rs
    Clock(u8),
}

#[derive(Clone, Copy, PartialEq)]
pub struct Font {
    pub size: f32,
    pub weight: i32,
    pub letters: Letters,
}

impl Font {
    pub const fn new(size: f32) -> Self {
        Self { size, weight: 400, letters: Letters::Text }
    }
    pub const fn semibold(size: f32) -> Self {
        Self { size, weight: 600, letters: Letters::Text }
    }
    pub const fn icons(size: f32) -> Self {
        Self { size, weight: 400, letters: Letters::Icons }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// The link with the graphics card. If the card resets, everything made with this is gone and a new one is needed.
pub struct Gpu {
    pub d3d: ID3D11Device,
    pub dxgi: IDXGIDevice,
    pub d2d: ID2D1Device,
    pub factory: ID2D1Factory1,
    pub write: IDWriteFactory,
    pub wic: IWICImagingFactory,
}

impl Gpu {
    pub fn new() -> Result<Rc<Self>> {
        unsafe {
            let connect = |kind| {
                let mut device = None;
                D3D11CreateDevice(None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, None)
                    .map(|_| device)
            };
            // Without a graphics card, Windows can still draw with the processor.
            let d3d = connect(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| connect(D3D_DRIVER_TYPE_WARP))?.ok_or_else(Error::empty)?;
            let dxgi: IDXGIDevice = d3d.cast()?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            Ok(Rc::new(Self {
                d2d: factory.CreateDevice(&dxgi)?,
                d3d,
                dxgi,
                factory,
                write: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                wic: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
            }))
        }
    }
}

pub type Picture = ID2D1Bitmap1;

pub struct Painter {
    pub gpu: Rc<Gpu>,
    pub dc: ID2D1DeviceContext,
    pub scale: f32,
    formats: RefCell<HashMap<(u32, i32, Letters), IDWriteTextFormat>>,
    shapes: RefCell<HashMap<&'static str, ID2D1PathGeometry1>>,
    kept: RefCell<HashMap<u64, (Picture, u32)>>,
    frame: Cell<u32>,
}

impl Painter {
    pub fn new(gpu: Rc<Gpu>, scale: f32) -> Result<Self> {
        let dc = unsafe { gpu.d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)? };
        unsafe { dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE) };
        let painter = Self { gpu, dc, scale, formats: Default::default(), shapes: Default::default(), kept: Default::default(), frame: Cell::new(0) };
        painter.set_scale(scale);
        Ok(painter)
    }

    fn set_scale(&self, scale: f32) {
        unsafe { self.dc.SetDpi(96.0 * scale, 96.0 * scale) };
    }

    // ---- Shapes ----

    fn brush(&self, ink: &Ink) -> Result<ID2D1Brush> {
        let list = |stops: &[(f32, Color)]| unsafe {
            let stops: Vec<_> = stops.iter().map(|&(position, color)| D2D1_GRADIENT_STOP { position, color: color.native() }).collect();
            self.dc.cast::<ID2D1RenderTarget>()?.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
        };
        unsafe {
            match ink {
                Ink::Flat(color) => self.dc.CreateSolidColorBrush(&color.native(), None)?.cast(),
                Ink::Line { stops, from, to } => {
                    let along = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2::new(from.0, from.1), endPoint: Vector2::new(to.0, to.1) };
                    self.dc.CreateLinearGradientBrush(&along, None, &list(stops)?)?.cast()
                }
                Ink::Round { stops, middle, size } => {
                    let around = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: Vector2::new(middle.0, middle.1), radiusX: size.0, radiusY: size.1, ..Default::default() };
                    self.dc.CreateRadialGradientBrush(&around, None, &list(stops)?)?.cast()
                }
            }
        }
    }

    fn rounded(area: Rect, corner: f32) -> D2D1_ROUNDED_RECT {
        let corner = corner.min(area.w / 2.0).min(area.h / 2.0).max(0.0);
        D2D1_ROUNDED_RECT { rect: area.native(), radiusX: corner, radiusY: corner }
    }

    pub fn fill(&self, area: Rect, corner: f32, ink: impl Into<Ink>) {
        let Ok(brush) = self.brush(&ink.into()) else { return };
        unsafe {
            if corner > 0.0 {
                self.dc.FillRoundedRectangle(&Self::rounded(area, corner), &brush);
            } else {
                self.dc.FillRectangle(&area.native(), &brush);
            }
        }
    }

    /// A line around the inside of an area.
    pub fn outline(&self, area: Rect, corner: f32, thickness: f32, ink: impl Into<Ink>) {
        let Ok(brush) = self.brush(&ink.into()) else { return };
        let half = thickness / 2.0;
        unsafe { self.dc.DrawRoundedRectangle(&Self::rounded(area.inset(half), corner - half), &brush, thickness, None) };
    }

    pub fn dot(&self, x: f32, y: f32, size: f32, ink: impl Into<Ink>) {
        self.fill(rect(x - size / 2.0, y - size / 2.0, size, size), size / 2.0, ink);
    }

    pub fn ring(&self, x: f32, y: f32, size: f32, thickness: f32, ink: impl Into<Ink>) {
        self.outline(rect(x - size / 2.0, y - size / 2.0, size, size), size / 2.0, thickness, ink);
    }

    pub fn oval(&self, area: Rect, ink: impl Into<Ink>) {
        let Ok(brush) = self.brush(&ink.into()) else { return };
        let oval = D2D1_ELLIPSE { point: Vector2::new(area.x + area.w / 2.0, area.y + area.h / 2.0), radiusX: area.w / 2.0, radiusY: area.h / 2.0 };
        unsafe { self.dc.FillEllipse(&oval, &brush) };
    }

    pub fn line(&self, points: &[(f32, f32)], thickness: f32, ink: impl Into<Ink>) {
        let Ok(brush) = self.brush(&ink.into()) else { return };
        unsafe {
            let style = self.round_ends();
            for pair in points.windows(2) {
                self.dc.DrawLine(Vector2::new(pair[0].0, pair[0].1), Vector2::new(pair[1].0, pair[1].1), &brush, thickness, style.as_ref());
            }
        }
    }

    /// Fills a shape written as "M x,y L x,y H x V y A rx,ry 0 large sweep x,y Z". It's read once and then kept.
    pub fn shape(&self, path: &'static str, x: f32, y: f32, scale: f32, ink: impl Into<Ink>) {
        let mut shapes = self.shapes.borrow_mut();
        if !shapes.contains_key(path) {
            let Ok(shape) = self.read_shape(path) else { return };
            shapes.insert(path, shape);
        }
        let Ok(brush) = self.brush(&ink.into()) else { return };
        self.moved(Matrix3x2 { m11: scale, m12: 0.0, m21: 0.0, m22: scale, m31: x, m32: y }, || unsafe {
            self.dc.FillGeometry(&shapes[path], &brush, None);
        });
    }

    /// A line along the edge of a shape like the one above, with round corners.
    pub fn shape_line(&self, path: &'static str, thickness: f32, ink: impl Into<Ink>) {
        let mut shapes = self.shapes.borrow_mut();
        if !shapes.contains_key(path) {
            let Ok(shape) = self.read_shape(path) else { return };
            shapes.insert(path, shape);
        }
        let Ok(brush) = self.brush(&ink.into()) else { return };
        unsafe { self.dc.DrawGeometry(&shapes[path], &brush, thickness, self.round_ends().as_ref()) };
    }

    fn round_ends(&self) -> Option<ID2D1StrokeStyle> {
        let round = D2D1_STROKE_STYLE_PROPERTIES1 { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, ..Default::default() };
        unsafe { self.gpu.factory.CreateStrokeStyle(&round, None) }.and_then(|s| s.cast()).ok()
    }

    fn read_shape(&self, path: &str) -> Result<ID2D1PathGeometry1> {
        unsafe {
            let shape = self.gpu.factory.CreatePathGeometry()?;
            let pen = shape.Open()?;
            let mut words = path.split([' ', ',']).filter(|w| !w.is_empty());
            let (mut x, mut y, mut is_open) = (0.0_f32, 0.0_f32, false);
            let mut numbers: Vec<f32> = Vec::new();
            let mut step = |what: char, n: &[f32], is_open: &mut bool| {
                let line = |to: (f32, f32)| {
                    pen.AddLine(Vector2::new(to.0, to.1));
                    to
                };
                match (what, n) {
                    ('M', &[nx, ny]) => {
                        pen.BeginFigure(Vector2::new(nx, ny), D2D1_FIGURE_BEGIN_FILLED);
                        *is_open = true;
                        (x, y) = (nx, ny);
                    }
                    ('L', &[nx, ny]) => (x, y) = line((nx, ny)),
                    ('H', &[nx]) => (x, y) = line((nx, y)),
                    ('V', &[ny]) => (x, y) = line((x, ny)),
                    ('A', &[rx, ry, turn, large, sweep, nx, ny]) => {
                        pen.AddArc(&D2D1_ARC_SEGMENT {
                            point: Vector2::new(nx, ny),
                            size: D2D_SIZE_F { width: rx, height: ry },
                            rotationAngle: turn,
                            sweepDirection: if sweep > 0.5 { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
                            arcSize: if large > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                        });
                        (x, y) = (nx, ny);
                    }
                    ('Z', _) => {
                        pen.EndFigure(D2D1_FIGURE_END_CLOSED);
                        *is_open = false;
                    }
                    _ => {}
                }
            };
            let mut what = ' ';
            loop {
                let word = words.next();
                let letter = word.and_then(|w| w.chars().next()).filter(|c| c.is_ascii_alphabetic());
                if word.is_none() || letter.is_some() {
                    step(what, &numbers, &mut is_open);
                    numbers.clear();
                }
                let Some(word) = word else { break };
                let rest = if let Some(letter) = letter {
                    what = letter;
                    &word[1..]
                } else {
                    word
                };
                if let Ok(number) = rest.parse() {
                    numbers.push(number);
                }
            }
            if is_open {
                pen.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            pen.Close()?;
            Ok(shape)
        }
    }

    /// A soft shadow around a rounded box. The middle stays empty, so see-through boxes don't turn dark.
    pub fn shadow(&self, area: Rect, corner: f32) {
        const REACH: i32 = 8;
        const LOWER: f32 = 2.5;
        let shade = |strength: f32| black(150.0 / 255.0 * strength);
        self.outside(area, corner, REACH as f32 + LOWER + 1.0, || {
            let low = area.shift(0.0, LOWER);
            self.fill(low, corner, shade(1.0));
            for i in 0..REACH {
                let left = 1.0 - (i as f32 + 0.5) / REACH as f32;
                self.outline(low.inset(-(i as f32) - 1.0), corner + i as f32 + 1.0, 1.0, shade(left * left));
            }
        });
    }

    // ---- Words ----

    fn format(&self, font: Font) -> Result<IDWriteTextFormat> {
        let key = ((font.size * 100.0) as u32, font.weight, font.letters);
        if let Some(known) = self.formats.borrow().get(&key) {
            return Ok(known.clone());
        }
        const USUAL: PCWSTR = w!("Segoe UI Variable Text");
        let own = match font.letters {
            Letters::Clock(which) => crate::taskbar::notes::FONTS.get(which as usize).map(|(_, name)| HSTRING::from(*name)).filter(|n| !n.is_empty()),
            _ => None,
        };
        let names: &[PCWSTR] = match (font.letters, &own) {
            (Letters::Icons, _) => &[w!("Segoe Fluent Icons"), w!("Segoe MDL2 Assets")],
            (_, Some(own)) => &[PCWSTR(own.as_ptr()), USUAL, w!("Segoe UI")],
            _ => &[USUAL, w!("Segoe UI")],
        };
        unsafe {
            let mut fonts = None;
            self.gpu.write.GetSystemFontCollection(&mut fonts, false)?;
            let fonts = fonts.ok_or_else(Error::empty)?;
            let is_there = |name: PCWSTR| {
                let (mut index, mut exists) = (0, BOOL(0));
                fonts.FindFamilyName(name, &mut index, &mut exists).is_ok() && exists.as_bool()
            };
            let name = names.iter().copied().find(|&n| is_there(n)).unwrap_or(names[names.len() - 1]);
            let format = self.gpu.write.CreateTextFormat(name, None, DWRITE_FONT_WEIGHT(font.weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, font.size, w!(""))?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            self.formats.borrow_mut().insert(key, format.clone());
            Ok(format)
        }
    }

    pub fn layout(&self, words: &str, font: Font, width: f32) -> Result<IDWriteTextLayout> {
        let text: Vec<u16> = words.encode_utf16().collect();
        unsafe { self.gpu.write.CreateTextLayout(&text, &self.format(font)?, width.max(0.0), 1000.0) }
    }

    /// How wide and tall some words are.
    pub fn measure(&self, words: &str, font: Font) -> (f32, f32) {
        let mut size = DWRITE_TEXT_METRICS::default();
        match self.layout(words, font, 10000.0) {
            Ok(layout) if unsafe { layout.GetMetrics(&mut size) }.is_ok() => (size.widthIncludingTrailingWhitespace, size.height),
            _ => (0.0, 0.0),
        }
    }

    /// Words on one line, in the middle of an area from top to bottom. They end in "…" if they don't fit.
    pub fn text(&self, words: &str, area: Rect, font: Font, align: Align, ink: impl Into<Ink>) {
        let (Ok(layout), Ok(brush)) = (self.layout(words, font, area.w), self.brush(&ink.into())) else { return };
        unsafe {
            let _ = layout.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            if let Ok(sign) = self.gpu.write.CreateEllipsisTrimmingSign(&layout) {
                let trimming = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
                let _ = layout.SetTrimming(&trimming, &sign);
            }
            let mut size = DWRITE_TEXT_METRICS::default();
            let _ = layout.GetMetrics(&mut size);
            let y = area.middle() - size.height / 2.0;
            // Whole pixels keep small letters sharp.
            let y = (y * self.scale).round() / self.scale;
            self.dc.DrawTextLayout(Vector2::new(area.x, y), &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        }
    }

    /// Words that were already laid out, with their top left corner here.
    pub fn draw_layout(&self, layout: &IDWriteTextLayout, x: f32, y: f32, ink: impl Into<Ink>) {
        let Ok(brush) = self.brush(&ink.into()) else { return };
        let y = (y * self.scale).round() / self.scale;
        unsafe { self.dc.DrawTextLayout(Vector2::new(x, y), layout, &brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) };
    }

    /// The same font, but small enough for the words to fit.
    pub fn fitted(&self, words: &str, font: Font, width: f32) -> Font {
        let (wide, _) = self.measure(words, font);
        if wide <= width { font } else { Font { size: (font.size * width / wide * 0.99).max(6.0), ..font } }
    }

    /// Soft light around words, in one color. Draw the words themselves on top of it.
    pub fn light_around(&self, words: &str, area: Rect, font: Font, align: Align, color: Color, blur: f32) {
        const EDGE: f32 = 28.0;
        let around = area.inset(-EDGE);
        let (w, h) = ((around.w * self.scale).ceil().max(1.0) as u32, (around.h * self.scale).ceil().max(1.0) as u32);
        let key = (words, w, h, font.size.to_bits(), font.weight, font.letters, align as u8, (color.r, color.g, color.b), blur.to_bits());
        let light = self.keep(("light", key), || {
            let sharp = self.make(w, h, |on| {
                on.moved(Matrix3x2 { m11: self.scale, m12: 0.0, m21: 0.0, m22: self.scale, m31: 0.0, m32: 0.0 }, || {
                    on.text(words, rect(EDGE, EDGE, area.w, area.h), font, align, Color { a: 1.0, ..color });
                });
            })?;
            self.make(w, h, |on| {
                on.blurred(&sharp, blur * self.scale);
                on.blurred(&sharp, blur * 0.45 * self.scale);
            })
        });
        if let Some(light) = light {
            self.picture(&light, rect(around.x, around.y, w as f32 / self.scale, h as f32 / self.scale), color.a);
        }
    }

    /// Words on as many lines as they need, from the top of an area down. Returns how tall they are.
    pub fn paragraph(&self, words: &str, area: Rect, font: Font, ink: impl Into<Ink>) -> f32 {
        let (Ok(layout), Ok(brush)) = (self.layout(words, font, area.w), self.brush(&ink.into())) else { return 0.0 };
        let mut size = DWRITE_TEXT_METRICS::default();
        unsafe {
            let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
            let _ = layout.GetMetrics(&mut size);
            self.dc.DrawTextLayout(Vector2::new(area.x, (area.y * self.scale).round() / self.scale), &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        }
        size.height
    }

    // ---- Pictures ----

    /// For pictures that already have about the right size.
    pub fn picture(&self, picture: &Picture, area: Rect, opacity: f32) {
        unsafe { self.dc.DrawBitmap(picture, Some(&area.native()), opacity, D2D1_INTERPOLATION_MODE_LINEAR, None, None) };
    }

    /// Fills an area with a picture. What doesn't fit falls off the sides.
    pub fn cover(&self, picture: &Picture, area: Rect, opacity: f32) {
        let size = unsafe { picture.GetSize() };
        let zoom = (area.w / size.width.max(1.0)).max(area.h / size.height.max(1.0));
        let (w, h) = (area.w / zoom, area.h / zoom);
        let part = rect((size.width - w) / 2.0, (size.height - h) / 2.0, w, h).native();
        unsafe { self.dc.DrawBitmap(picture, Some(&area.native()), opacity, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, Some(&part), None) };
    }

    /// Reads a png or jpg, no bigger than it has to be.
    pub fn read_picture(&self, bytes: &[u8], most_width: u32) -> Result<Picture> {
        unsafe {
            let stream = self.gpu.wic.CreateStream()?;
            stream.InitializeFromMemory(bytes)?;
            let decoder = self.gpu.wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
            let frame = decoder.GetFrame(0)?;
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h)?;
            let mut source: IWICBitmapSource = frame.cast()?;
            // A phone saves pictures the way it was held, with a note about how to turn them.
            if let Some(turn) = how_to_turn(&frame) {
                let turned = self.gpu.wic.CreateBitmapFlipRotator()?;
                // Turning reads the picture from all sides, and that's slow without a copy of it.
                turned.Initialize(&self.gpu.wic.CreateBitmapFromSource(&source, WICBitmapCacheOnLoad)?, turn)?;
                turned.GetSize(&mut w, &mut h)?;
                source = turned.cast()?;
            }
            if w > most_width {
                let scaler = self.gpu.wic.CreateBitmapScaler()?;
                let height = (h as f64 * most_width as f64 / w as f64).round().max(1.0) as u32;
                scaler.Initialize(&source, most_width, height, WICBitmapInterpolationModeFant)?;
                source = scaler.cast()?;
            }
            let converter = self.gpu.wic.CreateFormatConverter()?;
            converter.Initialize(&source, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
            self.dc.CreateBitmapFromWicBitmap(&converter, None)
        }
    }

    /// Keeps every pixel as sharp as it was.
    pub fn sharp_picture(&self, picture: &Picture, area: Rect) {
        unsafe { self.dc.DrawBitmap(picture, Some(&area.native()), 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None) };
    }

    /// The shape of a picture as a soft light in one color, or as a shadow in black
    pub fn light_of(&self, picture: &Picture, area: Rect, color: Color, blur: f32) {
        unsafe {
            let Ok(effect) = self.dc.CreateEffect(&CLSID_D2D1Shadow) else { return };
            let size = picture.GetSize();
            let zoom = area.w / size.width.max(1.0);
            effect.SetInput(0, picture, true);
            let _ = effect.SetValue(D2D1_SHADOW_PROP_BLUR_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &(blur / zoom).to_ne_bytes());
            let parts = [color.r, color.g, color.b].map(|c| c as f32 / 255.0);
            let parts: Vec<u8> = [parts[0], parts[1], parts[2], color.a].into_iter().flat_map(f32::to_ne_bytes).collect();
            let _ = effect.SetValue(D2D1_SHADOW_PROP_COLOR.0 as u32, D2D1_PROPERTY_TYPE_VECTOR4, &parts);
            if let Ok(image) = effect.GetOutput() {
                self.moved(Matrix3x2 { m11: zoom, m12: 0.0, m21: 0.0, m22: zoom, m31: area.x, m32: area.y }, || {
                    self.dc.DrawImage(&image, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
                });
            }
        }
    }

    /// A picture from its pixels: blue, green, red and how solid, already mixed with how solid they are.
    pub fn picture_from(&self, width: u32, height: u32, pixels: &[u8]) -> Result<Picture> {
        if pixels.len() < (width * height * 4) as usize {
            return Err(Error::empty());
        }
        let kind = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        unsafe { self.dc.CreateBitmap(D2D_SIZE_U { width, height }, Some(pixels.as_ptr() as _), width * 4, &kind) }
    }

    /// An empty picture you can draw on with `onto`.
    pub fn blank(&self, width: u32, height: u32) -> Result<Picture> {
        let kind = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
            ..Default::default()
        };
        unsafe { self.dc.CreateBitmap(D2D_SIZE_U { width: width.max(1), height: height.max(1) }, None, 0, &kind) }
    }

    /// Makes a new picture. Everything in it is in real pixels.
    pub fn make(&self, width: u32, height: u32, draw: impl FnOnce(&Painter)) -> Result<Picture> {
        // It has a painter of its own, because this one can be halfway through drawing something.
        let other = Painter::new(self.gpu.clone(), 1.0)?;
        let picture = other.blank(width, height)?;
        unsafe {
            other.dc.SetTarget(&picture);
            other.dc.BeginDraw();
            other.dc.Clear(None);
            draw(&other);
            other.dc.EndDraw(None, None)?;
            other.dc.SetTarget(None);
        }
        Ok(picture)
    }

    /// The pixels of a picture from the top left, as blue, green, red and see-through. The graphics card's own memory
    /// can't be read, so this copies the picture to a place that can.
    pub fn pixels(&self, picture: &Picture) -> Result<Vec<u8>> {
        unsafe {
            let size = picture.GetPixelSize();
            let kind = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let copy = self.dc.CreateBitmap(size, None, 0, &kind)?;
            copy.CopyFromBitmap(None, picture, None)?;
            let map = copy.Map(D2D1_MAP_OPTIONS_READ)?;
            let row = size.width as usize * 4;
            let all = std::slice::from_raw_parts(map.bits, (map.pitch * size.height) as usize);
            let pixels = all.chunks(map.pitch as usize).flat_map(|line| &line[..row]).copied().collect();
            copy.Unmap()?;
            Ok(pixels)
        }
    }

    /// Makes a picture once, and keeps it for as long as it's in every frame.
    pub fn keep(&self, name: impl Hash, make: impl FnOnce() -> Result<Picture>) -> Option<Picture> {
        let mut hash = DefaultHasher::new();
        name.hash(&mut hash);
        let (key, frame) = (hash.finish(), self.frame.get());
        if let Some((picture, used)) = self.kept.borrow_mut().get_mut(&key) {
            *used = frame;
            return Some(picture.clone());
        }
        let picture = make().ok()?;
        self.kept.borrow_mut().insert(key, (picture.clone(), frame));
        Some(picture)
    }

    pub fn next_frame(&self) {
        let now = self.frame.get().wrapping_add(1);
        self.frame.set(now);
        self.kept.borrow_mut().retain(|_, (_, used)| now.wrapping_sub(*used) <= 2);
    }

    /// Draws a picture out of focus.
    pub fn blurred(&self, picture: &Picture, amount: f32) {
        unsafe {
            let Ok(effect) = self.dc.CreateEffect(&CLSID_D2D1GaussianBlur) else { return };
            effect.SetInput(0, picture, true);
            let set = |what: D2D1_GAUSSIANBLUR_PROP, kind, value: &[u8]| {
                let _ = effect.SetValue(what.0 as u32, kind, value);
            };
            set(D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION, D2D1_PROPERTY_TYPE_FLOAT, &amount.to_ne_bytes());
            set(D2D1_GAUSSIANBLUR_PROP_BORDER_MODE, D2D1_PROPERTY_TYPE_ENUM, &(D2D1_BORDER_MODE_HARD.0 as u32).to_ne_bytes());
            if let Ok(image) = effect.GetOutput() {
                self.dc.DrawImage(&image, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
            }
        }
    }

    // ---- Where and how things are drawn ----

    /// Turned around a point, and maybe bigger or smaller.
    pub fn turned(&self, degrees: f32, zoom: f32, (x, y): (f32, f32), draw: impl FnOnce()) {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let (sin, cos) = (sin * zoom, cos * zoom);
        self.moved(Matrix3x2 { m11: cos, m12: sin, m21: -sin, m22: cos, m31: x - x * cos + y * sin, m32: y - x * sin - y * cos }, draw);
    }

    pub fn moved(&self, by: Matrix3x2, draw: impl FnOnce()) {
        unsafe {
            let mut before = Matrix3x2::default();
            self.dc.GetTransform(&mut before);
            self.dc.SetTransform(&(by * before));
            draw();
            self.dc.SetTransform(&before);
        }
    }

    /// Only draws inside a rounded box, and see-through if `opacity` is below 1.
    pub fn inside(&self, area: Rect, corner: f32, opacity: f32, draw: impl FnOnce()) {
        if corner <= 0.0 && opacity >= 1.0 {
            unsafe { self.dc.PushAxisAlignedClip(&area.native(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
            draw();
            unsafe { self.dc.PopAxisAlignedClip() };
            return;
        }
        let mask = unsafe { self.gpu.factory.CreateRoundedRectangleGeometry(&Self::rounded(area, corner)) };
        self.masked(mask.and_then(|m| m.cast()), area, opacity, draw);
    }

    /// Only draws around a rounded box, not in it.
    fn outside(&self, area: Rect, corner: f32, reach: f32, draw: impl FnOnce()) {
        let around = area.inset(-reach);
        let mask = || unsafe {
            let hole = self.gpu.factory.CreateRoundedRectangleGeometry(&Self::rounded(area, corner))?;
            let all = self.gpu.factory.CreateRectangleGeometry(&around.native())?;
            let list = [Some(all.cast::<ID2D1Geometry>()?), Some(hole.cast()?)];
            self.gpu.factory.CreateGeometryGroup(D2D1_FILL_MODE_ALTERNATE, &list)?.cast()
        };
        self.masked(mask(), around, 1.0, draw);
    }

    fn masked(&self, mask: Result<ID2D1Geometry>, area: Rect, opacity: f32, draw: impl FnOnce()) {
        let layer = D2D1_LAYER_PARAMETERS1 {
            contentBounds: area.native(),
            geometricMask: std::mem::ManuallyDrop::new(mask.ok()),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity,
            opacityBrush: std::mem::ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        unsafe {
            self.dc.PushLayer(&layer, None);
            draw();
            self.dc.PopLayer();
        }
        drop(std::mem::ManuallyDrop::into_inner(layer.geometricMask));
    }
}

/// How a photo has to be turned, if it does.
fn how_to_turn(frame: &IWICBitmapFrameDecode) -> Option<WICBitmapTransformOptions> {
    use windows::Win32::System::Variant::VT_UI2;
    unsafe {
        let notes = frame.GetMetadataQueryReader().ok()?;
        let mut value = Default::default();
        notes.GetMetadataByName(w!("/app1/ifd/{ushort=274}"), &mut value).ok()?;
        let inner = &value.Anonymous.Anonymous;
        if inner.vt != VT_UI2 {
            return None;
        }
        match inner.Anonymous.uiVal {
            3 => Some(WICBitmapTransformRotate180),
            6 => Some(WICBitmapTransformRotate90),
            8 => Some(WICBitmapTransformRotate270),
            _ => None,
        }
    }
}
