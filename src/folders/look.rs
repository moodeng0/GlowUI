//! How windows should look, and what File Explorer should do.

use crate::{
    taskbar::{
        look::{as_hex, to_byte},
        notes::{self, extra, glass, window},
    },
    ui::paint::{Color, rgb},
};
use serde::{Deserialize, Serialize};

/// What windows are made of
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Glass {
    /// The way Windows draws them
    #[default]
    Normal,
    Clear,
    Blur,
    Deep,
    Mica,
    Solid,
}

impl Glass {
    pub const ALL: [(Glass, &str, &str); 6] = [
        (Glass::Normal, "Normal", "The way Windows does it"),
        (Glass::Clear, "Clear", "Like a clean window"),
        (Glass::Blur, "Blur", "Soft, see-through glass"),
        (Glass::Deep, "Deep", "Darker, and easy to read on"),
        (Glass::Mica, "Mica", "A hint of your wallpaper"),
        (Glass::Solid, "Solid", "One color, no glass"),
    ];

    /// Mica always has Windows' own color.
    pub fn has_color(self) -> bool {
        !matches!(self, Glass::Normal | Glass::Mica)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct WindowLook {
    pub glass: Glass,
    #[serde(with = "as_hex")]
    pub color: Color,
    /// How much of the color to mix in, from 0 to 1
    pub tint: f64,
    // Which windows
    pub folders: bool,
    /// Tabs, the address bar and the buttons too
    pub top_bar: bool,
    pub control_panel: bool,
    /// Properties, copying and so on
    pub dialogs: bool,
    /// Windows' own Settings
    pub settings_app: bool,
    /// Off until you ask for it, because Windows wants your permission for this one
    pub task_manager: bool,
}

impl WindowLook {
    pub const NORMAL: WindowLook = WindowLook {
        glass: Glass::Normal,
        color: rgb(0x101826),
        tint: 0.5,
        folders: true,
        top_bar: true,
        control_panel: true,
        dialogs: true,
        settings_app: true,
        task_manager: false,
    };

    pub fn is_on(&self) -> bool {
        self.glass != Glass::Normal && (self.folders || self.control_panel || self.dialogs || self.settings_app || self.task_manager)
    }

    /// The same glass and color, on the windows of another one
    pub fn on(&self, which: &WindowLook) -> WindowLook {
        WindowLook { glass: self.glass, color: self.color, tint: self.tint, ..*which }
    }

    /// How much of the color you see
    pub fn strength(&self) -> f64 {
        if self.glass == Glass::Solid { 1.0 } else { self.tint }
    }
}

impl Default for WindowLook {
    fn default() -> Self {
        Self::NORMAL
    }
}

/// What File Explorer can do on top.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Extras {
    pub folder_sizes: bool,
    pub smooth_scrolling: bool,
    /// Round corners for the bars that show how full a disk is
    pub round_bars: bool,
    /// How far one click of the wheel goes. 1 is as far as in a web browser.
    pub reach: f64,
    /// How long it glides, in seconds
    pub glide: f64,
}

pub const REACH: (f64, f64) = (0.4, 2.5);
pub const GLIDE: (f64, f64) = (0.1, 0.8);

impl Extras {
    pub const NORMAL: Extras = Extras { folder_sizes: false, smooth_scrolling: false, round_bars: false, reach: 1.0, glide: 0.3 };
}

impl Default for Extras {
    fn default() -> Self {
        Self::NORMAL
    }
}

/// Everything the helper in Explorer needs to know, in the way it wants to hear it.
pub fn for_helper(look: &WindowLook, extras: &Extras) -> notes::FolderLook {
    let add = |parts: &[(bool, i32)]| parts.iter().filter(|(on, _)| *on).map(|(_, bit)| bit).sum();
    let c = look.color;
    notes::FolderLook {
        glass: match look.glass {
            Glass::Normal => glass::NONE,
            Glass::Clear => glass::CLEAR,
            Glass::Blur => glass::BLUR,
            Glass::Deep => glass::DEEP,
            Glass::Mica => glass::MICA,
            Glass::Solid => glass::SOLID,
        },
        color: u32::from_be_bytes([to_byte(look.strength()), c.r, c.g, c.b]),
        windows: add(&[(look.folders, window::FOLDERS), (look.control_panel, window::CONTROL_PANEL), (look.dialogs, window::DIALOGS)]),
        extras: add(&[
            (extras.folder_sizes, extra::FOLDER_SIZES),
            (extras.smooth_scrolling, extra::SMOOTH_SCROLLING),
            (look.top_bar, extra::TOP_BAR),
            (extras.round_bars, extra::ROUND_BARS),
        ]),
        scroll_reach: (extras.reach.clamp(REACH.0, REACH.1) * 100.0).round() as i32,
        scroll_time: (extras.glide.clamp(GLIDE.0, GLIDE.1) * 1000.0).round() as i32,
    }
}
