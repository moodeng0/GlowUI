<div align="center">

<img src="assets/logo.png" width="96" alt="GlowUI logo">

# GlowUI

**All of Windows, your way.**

<img src="https://img.shields.io/badge/Windows-11-0078D6" alt="Windows 11">
<img src="https://img.shields.io/badge/made_with-Rust-B7410E" alt="Made with Rust">
<img src="https://img.shields.io/badge/license-GPL--3.0-2E7D32" alt="GPL-3.0 license">

**[Download](https://github.com/moodeng0/GlowUI/releases/latest)** |
[Report a bug](https://github.com/moodeng0/GlowUI/issues/new)

<img src="docs/folder.jpg" alt="A Windows 11 desktop with GlowUI: a see-through File Explorer window, a glass taskbar that shows the song that's playing, and glass widgets along both sides">

</div>

## What is GlowUI?

GlowUI changes how Windows 11 looks. It makes your windows see-through, puts the song you're playing on the taskbar with its lyrics, makes a theme out of your wallpaper, and gives you new cursors and widgets. Everything [Glowbar](https://github.com/moodeng0/Glowbar) does is in it too.

Every page has a picture of what you'll get, on your own wallpaper. Your PC only changes when you click **Apply**. If you can't find something, start typing and the search takes you there.

It's one small file of about 2.5 MB. There are no ads, no tracking and nothing to sign up for.

## Features

**Themes**

- **Made from your wallpaper.** GlowUI picks the colors out of it, or out of any other picture, and changes everything to match.
- **Ready-made ones.** Glow, Crystal, Frost, Night, Ocean, Sunset and Mint change everything in one click.

<img src="docs/home.jpg" alt="The Home page of GlowUI, with four looks made from the colors of the wallpaper, and ready-made themes below">

**Windows**

- **Glass for File Explorer.** Clear, blurred, deep, Mica or a solid color, with the tabs and the address bar included.
- **The rest of Windows too.** The Settings app, Properties, the Run box, copying files and the Control Panel.
- **Task Manager.** Glass on all of its pages. Windows asks for your permission once, because Task Manager runs as administrator. It's off until you turn it on.
- **Any color.** Pick one and choose how strong it is.
- **See-through apps.** Pick any open app and make its whole window see-through.

**File Explorer**

- **Folder sizes.** The details view shows how big folders are, and can sort by it.
- **Smooth scrolling.** Your mouse wheel glides instead of jumping. You choose how far and how long.
- **Round disk bars.** The bars in This PC that show how full a disk is get round ends.
- **Handy switches.** File endings, hidden files, compact rows, check boxes, opening in This PC, and the old right-click menu.

<img src="docs/dark.jpg" alt="File Explorer in dark glass over a gray wallpaper, with a split taskbar and widgets in the same colors">

**Taskbar**

- **Glass, floating or split,** on any side of the screen, with glass for Start, Search, quick settings, notifications and the calendar.
- **Clocks.** Four layouts, eight kinds of letters, any size, and one or two colors.
- **Quick settings.** Themes for the buttons and the volume bar, such as Bubble, Candy and Neon.
- **Your song.** Its name, artist and cover, with buttons to go back, pause and skip. It works with Spotify and most other players.
- **Lyrics and motion.** Glowing lyrics that follow the song, moving bars, a turning record and a progress line. All of it is off until you turn it on.

<img src="docs/music.jpg" alt="The Music page, with a picture of a glass taskbar that shows a song, its buttons and its lyrics">

**Extras**

- **Cursors.** Eight sets in any color, from tiny to huge. You can also draw your own, square by square, or use a picture.
- **Widgets.** Clocks, your song, lyrics, weather, a calendar, photos, notes, a to-do list, a timer, and how busy your PC, internet and disks are. Drag them where you like.
- **Backups.** Save everything you picked in one file.

<img src="docs/widgets.jpg" alt="A desktop with widgets for the song, disks, weather, the PC, a clock, a to-do list, the internet and a calendar, and a split glass taskbar with lyrics">

## Install

You need Windows 11 (64-bit), version 22H2 or newer. Glass windows need the dark mode of Windows.

1. Close other apps that change the taskbar or File Explorer.
2. Download **GlowUISetup.exe** from the [latest release](https://github.com/moodeng0/GlowUI/releases/latest) and open it.
3. Click **Install**.

> [!NOTE]
> Windows may say "Windows protected your PC". That's because GlowUI isn't signed with a paid certificate. If you downloaded it from this page, click **More info**, then **Run anyway**.

You don't need Glowbar next to it. GlowUI closes Glowbar when it changes the taskbar, because only one of them can.

To remove it, go to Windows **Settings > Apps**.

GlowUI is new and has only been tested on one PC so far. If something acts up, please [report it](https://github.com/moodeng0/GlowUI/issues/new) and say which version of Windows you have.

## Good to know

- Exit GlowUI and your windows and taskbar go back to normal. Cursors stay until you pick **Windows** again or remove GlowUI.
- The words in glass windows stay white, so dark colors read best.
- Smooth scrolling works in the list of files, not in the folder tree on the left.
- Big folders take a moment to count. Their size shows up when it's done.
- The old right-click menu shows up after you restart your PC.
- Task Manager only gets glass while its own theme is dark. You can take back the permission for it on the **Settings** page of GlowUI.
- Not every song has lyrics, and some only have them without the right times. Those don't show up.

## How it works

Windows has no settings for most of this, so GlowUI loads a small helper into Windows Explorer, the program behind folders and the taskbar. The helper paints glass where the background was, and fills in the sizes of folders. When GlowUI closes, the helper puts everything back.

If you turn on glass for the pop-ups, the Windows programs behind those (StartMenuExperienceHost, SearchHost, ShellHost and ShellExperienceHost) get the helper too. So does the Settings app (SystemSettings) if you pick glass for it.

Task Manager runs as administrator, so a normal program can't reach it. If you turn on glass for it and say yes when Windows asks, GlowUI puts a copy of itself and the helper in `Program Files\GlowUI`, and adds a task to the Windows Task Scheduler that starts this copy. The task has no schedule. GlowUI starts it when you open Task Manager, it loads the helper there, and then it closes again. The rest of GlowUI doesn't run as administrator. Taking back the permission or removing GlowUI deletes the copy and the task.

## Privacy

GlowUI has no tracking and no accounts. It goes online for three things. You can switch off the first in the settings, and the other two are off until you use them:

- **New versions.** Once an hour, GlowUI asks GitHub if there's a newer version. That question says nothing about you or your PC. It downloads the new version if you say yes or picked **Automatic**.
- **Lyrics.** [LRCLIB](https://lrclib.net) gets the name and artist of the song that's playing.
- **The weather widget.** [Open-Meteo](https://open-meteo.com) gets the name of the town you typed in, and then its place on the map.

Like any website, these can see your internet address. Everything else stays on your PC.

## Build from source

You need Windows 11 and [Rust](https://rustup.rs).

```powershell
.\build.ps1            # make Release\GlowUISetup.exe
cargo run --release    # start the app without installing it, after the first build
cargo test
```

If GlowUI is already running, exit it from the tray first. The app is in `src`, and the part that runs inside Windows Explorer is in `helper`.

## License

GlowUI is free software under the [GPL-3.0 license](LICENSE). You can use, change and share it. If you share your own version, share its code under the same license.

GlowUI isn't affiliated with Microsoft or Spotify.
