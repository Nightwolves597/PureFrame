<p align="center">
  <img src="assets/banner.png" alt="PureFrame" width="100%">
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0B0F1A?logo=windows&logoColor=22D3EE" alt="Windows 10 and 11">
  <img src="https://img.shields.io/badge/GPU-NVIDIA%20%7C%20AMD%20%7C%20Intel-0B0F1A?logoColor=22D3EE" alt="Any GPU">
  <img src="https://img.shields.io/badge/Rust-0B0F1A?logo=rust&logoColor=8B5CF6" alt="Rust">
  <img src="https://img.shields.io/badge/license-MIT-0B0F1A" alt="MIT license">
</p>

PureFrame sits in your tray and watches for games. The moment one starts, it closes or pauses everything your game doesn't need (browsers, chat apps, launchers' leftovers, tray junk, updaters) so the game gets the CPU, RAM and VRAM. While you play it keeps things clear. When the game closes, everything comes back: paused apps resume and closed apps reopen, browsers with their tabs.

It works on any Windows 10 or 11 PC with any CPU, any amount of RAM and any GPU (NVIDIA, AMD or Intel), because it only uses what Windows itself provides. PureFrame itself is a single 1 MB file that uses about 1 MB of RAM while it watches.

**[Download](../../releases/latest)** · [Is it safe?](#is-it-safe) · [What's kept, what goes](#whats-kept-what-goes) · [Report an app it got wrong](../../issues/new/choose)

## Why

Plenty of RAM and VRAM gets eaten by things you aren't using while you play. A browser with a few tabs can hold hundreds of MB of VRAM. Discord, Spotify, Teams and the rest each keep a GPU process alive. On a card with 2 to 4 GB of VRAM, that's the difference between textures on Medium and textures on Low, or between smooth and stuttering.

The usual "game booster" answer is a pile of permanent registry tweaks, services disabled for good and "RAM cleaners" that empty a cache Windows refills a second later. PureFrame goes for what actually holds the memory: the programs using it. It stops them, plus a few Windows services and effects, only while you play, and puts all of it back afterwards.

## Is it safe?

It closes programs, so that's a fair question.

- **Unsaved work isn't thrown away.** Apps with a window are closed like clicking their X. If one asks to save, it's paused instead of closed. Forcing apps to close is off unless you turn it on or put an app on your "Always close" list.
- **It never touches** Wi-Fi, Bluetooth, antivirus, Windows Defender, anti-cheat, drivers, VPNs, accessibility tools or Windows itself. It doesn't read or change your game.
- **Everything it changes is written down and undone after.** That's transparency, window animations, power mode, Game Bar's background recording, process priorities and, only as admin, Windows services. [This file](src/core/services.rs) lists every one it can stop. Services are stopped, never disabled. If PureFrame or your PC crashes mid-game, the next start puts it all back.
- **It only goes online to update.** That's when you press **Check for updates**, or once a day if you turn that on. It asks GitHub for the newest version and sends nothing about you or your PC. No account, no telemetry. The download has to match the checksum GitHub published, or it's thrown away.
- **Windows may warn you when you first run it.** That's because the file isn't signed with a paid certificate, not because something was found in it. The code is all here, and the downloads are built from it by [GitHub Actions](../../actions), where every version has to pass a test that runs the app on a real Windows machine.
- **To remove it,** turn off **Start with Windows**, choose Exit in the tray menu and delete the file. Settings and logs are in `%APPDATA%\PureFrame` and `%LOCALAPPDATA%\PureFrame`.

It's still a young project. Save your work before the first few games, like you would with any new tool, and [tell me](../../issues/new/choose) if it gets something wrong.

## What it does

- **Spots games on its own.** Anything installed by Steam, Epic, GOG, Xbox, Riot, EA, Ubisoft, Battle.net, Rockstar and others; anything Windows' own Game Bar recognizes as a game; anything a launcher starts; emulators running a game; and any fullscreen app that's working the GPU hard. You can also mark any exe as a game yourself.
- **Closes apps politely.** It clicks the X for them (the same `WM_CLOSE` message). If an app hides in the tray instead of quitting, it's ended. If an app asks "Save changes?", it's never forced: it's paused instead.
- **Closes editors too, safely.** Office, code editors, Photoshop and Firefox get the X click like everything else, because only closing frees their VRAM. If one asks to save, it's paused instead, so no work is lost. (Turn this off in Settings to pause them instead.)
- **Pauses what must never be closed.** Terminals (they may be running a long job), archive and copy tools, VMs, installers and script runtimes are frozen (no CPU, no GPU work) and their memory is moved out of RAM. They pick up exactly where they were.
- **Trims Windows itself.** Search, Widgets, Phone Link and other shell extras are ended (Windows starts them again when you open them). Transparency and window animations are switched off. As admin, it also stops Windows services from a checked list of useless ones: search indexing, SysMain, telemetry, Windows Update, printing and more. Anything not on that list keeps running, and Wi-Fi, Bluetooth and network services can't be stopped at all. The taskbar and desktop close too while you play (turn that off in Settings if you use the Windows key or volume keys in games). Game Bar background recording is paused too, and kept launchers have their idle memory moved out of RAM. When the game ends or you press Restore, Windows comes back first and right away, then your apps one at a time.
- **Stops CPU spikes.** Launchers and laptop control centers keep running but in Windows' efficiency mode, and PureFrame itself is about as light as a program gets: 1 MB of RAM and under 1 ms of CPU time per second while it watches, no graphics memory at all.
- **Keeps it clear while you play.** Background programs that pop up mid-game (updaters, sync apps) get the same treatment. Things you start yourself are left alone.
- **Shows what's eating your VRAM.** Home shows your RAM, CPU, GPU and VRAM in big numbers, how much of it your next game gets back, and every app with what will happen to it. **Usage** splits RAM, video memory or CPU by kind of program, then program by program, including what Windows and the graphics driver keep for themselves.
- **Small, real tweaks.** Your game gets "Above normal" CPU priority, launchers drop to "Below normal", and Windows' power mode is switched to Best performance. All of it is undone after.
- **Puts everything back.** Even if PureFrame or your PC crashes mid-game: the session is saved to disk, and the next start resumes paused apps and undoes the rest.

## What's kept, what goes

| Kept, unless you say otherwise | Closed (reopened after) | Paused (resumed after) |
|---|---|---|
| The game and everything it started | Chromium browsers: Chrome, Edge, Brave, Opera, Vivaldi (tabs come back) | Terminals, PowerShell, VMs |
| Windows' core: the compositor, sign-in, sound, internet | Discord, Teams, Zoom, Spotify (unless you tick "keep") | Archive and copy tools, installers, updaters |
| Antivirus and Windows Security | Word, Excel, VS Code, Photoshop, Firefox... (paused instead if they ask to save) | node, python, java and other runtimes |
| Anti-cheat (EAC, BattlEye, Vanguard, FACEIT...) | Tray apps: OneDrive, Dropbox, torrents, download managers... | |
| Launchers your games need (Steam, Epic, Battle.net...) | Windows extras: Search, Widgets, Phone Link (Windows restarts them on demand) | |
| Monitoring: MSI Afterburner, RTSS, HWiNFO, PresentMon, GPU overlays, Task Manager | Any other app or background process | |
| Drivers' helpers, audio, mouse/keyboard software, fan and RGB control, laptop control centers | | |
| VPNs and gaming network tools, accessibility tools | | |
| OBS and other streaming/recording tools, screenshot tools (on by default, can be turned off) | | |

Click any app on the Home page to choose what happens to it when a game starts, or to mark it as a game. The X at the end of its row closes it right away. Your choices win over the built-in rules, except for security software and anti-cheat, which are always kept.

## How it works

```mermaid
flowchart LR
    A[Watching<br/>every 3 s] -->|game starts| B[Build a plan<br/>from the process tree]
    B --> C[Close apps<br/>politely]
    B --> D[Pause apps with<br/>unsaved work]
    B --> E[Game priority up<br/>power mode up]
    C --> F[Game running:<br/>keep things clear]
    D --> F
    E --> F
    F -->|game closes| G[Resume, reopen,<br/>undo tweaks]
    G --> A
```

The plan is built from the process tree, not just names:

- Anything started by the game, a launcher, an overlay or a hardware tool is kept with it.
- Whatever started the game (a terminal, a mod manager) is kept too, and so is whatever started PureFrame.
- A program and its same-named children are handled as one app (all 30 `chrome.exe` processes are one browser).
- Windows reuses process IDs, so every action checks the process start time first. PureFrame can't hit the wrong process by accident.

## Install

1. Download `PureFrame-<version>-win-x64.exe` from the [Releases](../../releases) page (`win-arm64.exe` for ARM PCs).
2. Run it. Nothing to install.
3. That's it. While it's open (also hidden in the tray) it boosts every game you start. It asks once if it should start with Windows. You can change both at the bottom left.

To update, press **Check for updates** at the bottom left. (Or download the new version and open it: it replaces the old one by itself.) Keep the file somewhere it can stay: automatic start opens it from there.

Windows SmartScreen may warn the first time because the exe isn't code-signed. Click **More info**, then **Run anyway**. The full source is here if you'd rather build it yourself.

PureFrame runs as a normal user by default. Apps that run as admin can only be closed if PureFrame runs as admin too: use **Restart as admin** at the bottom left of the window.

**Hotkey:** `Ctrl + Alt + Shift + B` boosts whatever game is in front (handy for games it doesn't recognize yet). Press it again to restore everything.

## Settings

Everything is on the **Settings** and **Your lists** pages, saved as you change it, and stored in `%APPDATA%\PureFrame\config.json`:

- **When a game starts:** close or pause apps with a window and background apps, editors and Office, Windows extras, and programs that start mid-game.
- **Keep running:** voice chat, music, streaming and recording, launchers, monitoring tools, control centers.
- **Windows, while you play:** services (admin), transparency and animations, background recording, power mode, priorities, efficiency mode.
- **Finding games:** which ways of spotting a game to use.
- **Your lists:** games, never games, always keep, always close, always pause.

The activity log is at `%LOCALAPPDATA%\PureFrame\pureframe.log`.

## Good to know

- **Only closing frees VRAM.** A paused app is frozen, but its graphics memory stays allocated until it exits. If an app you pause holds a lot of VRAM, put it on your close list.
- **Paused apps look frozen.** If you alt-tab to one mid-game it shows "Not responding". That's expected; it wakes up when the game closes, or right away if you press Restore.
- **Anti-cheat friendly.** PureFrame never touches the game's memory or files, never injects anything and never closes anti-cheat. It only sets the game's priority, which some anti-cheats block (harmless, it just won't change).
- **Run it as admin for the full effect.** Without admin, Windows services and apps that run as admin are left alone. Turn **Start with Windows** off and on again while running as admin and it starts as admin at every sign-in, with no prompt.
- **Some VRAM always stays in use.** Windows' desktop compositor (dwm.exe) needs a few hundred MB for your screen, more on high-resolution or high-refresh displays, and the driver keeps some for itself. That part can't be freed by any app, and it's shown separately on the Usage page.

## Build from source

You need [Rust](https://rustup.rs) 1.88 or newer.

```powershell
git clone https://github.com/Nightwolves597/PureFrame.git
cd PureFrame
cargo test
cargo build --release
```

`target\release\PureFrame.exe` is the whole app.

```
src/core/       Rules and decisions (no Windows calls, fully unit tested)
  known.rs      The built-in lists: what's a launcher, an overlay, anti-cheat...
  classify.rs   What a process is and what happens to it
  plan.rs       The process-tree logic: groups, inheritance, safety
  detect.rs     How games are spotted
  services.rs   Which Windows services stop and which never do
src/win/        Everything that talks to Windows: scanning, GPU counters, pause/close/reopen, services
src/engine.rs   The background thread that ties it together
src/ui/         The window: a small canvas and the pages drawn on it
src/app.rs      Tray icon, hotkey, window and messages
tests/          smoke.ps1, bare.ps1 and update.ps1 run the real app on Windows, start to finish
```

## Versions

See the [changelog](CHANGELOG.md) for what changed in each version.

## Contributing

Did it close something it shouldn't, or miss your game? [Fill in the short form](../../issues/new/choose); you don't need to know any code.

The most useful contribution is teaching PureFrame about more apps. If something gets closed that shouldn't (a peripheral tool, a launcher, an overlay), or a game isn't detected, add it to the right list in [`known.rs`](src/core/known.rs), add a test if it's a new kind of rule, and open a pull request.

## License

[MIT](LICENSE)
