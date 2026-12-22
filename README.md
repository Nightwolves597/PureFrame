<p align="center">
  <img src="assets/banner.png" alt="PureFrame" width="100%">
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0B0F1A?logo=windows&logoColor=22D3EE" alt="Windows 10 and 11">
  <img src="https://img.shields.io/badge/GPU-NVIDIA%20%7C%20AMD%20%7C%20Intel-0B0F1A?logoColor=22D3EE" alt="Any GPU">
  <img src="https://img.shields.io/badge/.NET-8-0B0F1A?logo=dotnet&logoColor=8B5CF6" alt=".NET 8">
  <img src="https://img.shields.io/badge/license-MIT-0B0F1A" alt="MIT license">
</p>

PureFrame sits in your tray and watches for games. The moment one starts, it closes or pauses everything your game doesn't need (browsers, chat apps, launchers' leftovers, tray junk, updaters) so the game gets the CPU, RAM and VRAM. While you play it keeps things clear. When the game closes, everything comes back: paused apps resume and closed apps reopen, browsers with their tabs.

It works on any Windows 10 or 11 PC with any CPU, any amount of RAM and any GPU (NVIDIA, AMD or Intel), because it only uses what Windows itself provides.

## Why

Plenty of RAM and VRAM gets eaten by things you aren't using while you play. A browser with a few tabs can hold hundreds of MB of VRAM. Discord, Spotify, Teams and the rest each keep a GPU process alive. On a card with 2 to 4 GB of VRAM, that's the difference between textures on Medium and textures on Low, or between smooth and stuttering.

The usual "game booster" answer is a pile of registry tweaks, disabled services and "RAM cleaners" that empty a cache Windows refills a second later. PureFrame doesn't do any of that. It does the one thing that actually frees memory: it stops the programs that are using it, and it puts them back afterwards.

## What it does

- **Spots games on its own.** Anything installed by Steam, Epic, GOG, Xbox, Riot, EA, Ubisoft, Battle.net, Rockstar and others; anything Windows' own Game Bar recognizes as a game; anything a launcher starts; emulators running a game; and any fullscreen app that's working the GPU hard. You can also mark any exe as a game yourself.
- **Closes apps politely.** It clicks the X for them (the same `WM_CLOSE` message). If an app hides in the tray instead of quitting, it's ended. If an app asks "Save changes?", it's never forced: it's paused instead.
- **Closes editors too, safely.** Office, code editors, Photoshop and Firefox get the X click like everything else, because only closing frees their VRAM. If one asks to save, it's paused instead, so no work is lost. (Turn this off in Settings to pause them instead.)
- **Pauses what must never be closed.** Terminals (they may be running a long job), archive and copy tools, VMs, installers and script runtimes are frozen (no CPU, no GPU work) and their memory is moved out of RAM. They pick up exactly where they were.
- **Trims Windows itself.** Search, Widgets, Phone Link and other shell extras are ended (Windows starts them again when you open them). Transparency and window animations are switched off. As admin, it also pauses Windows services a game doesn't need: search indexing, SysMain, telemetry, Windows Update, Delivery Optimization, printing and more. Game Bar background recording is paused too, and kept launchers have their idle memory moved out of RAM. Everything is put back after.
- **Stops CPU spikes.** Launchers and laptop control centers keep running but in Windows' efficiency mode, and PureFrame runs itself at low priority in efficiency mode, reading the expensive GPU counters only every few seconds.
- **Keeps it clear while you play.** Background programs that pop up mid-game (updaters, sync apps) get the same treatment. Things you start yourself are left alone.
- **Shows what's eating your VRAM.** The dashboard lists every app with its CPU, RAM, VRAM and GPU use, and what will happen to it when a game starts. **Usage breakdown** (or a click on a card) splits CPU, RAM or video memory by kind of program, then program by program. The VRAM card splits the total into apps, Windows itself (the desktop compositor) and memory the driver keeps for itself.
- **Small, real tweaks.** Your game gets "Above normal" CPU priority, launchers drop to "Below normal", and Windows' power mode is switched to Best performance. All of it is undone after.
- **Puts everything back.** Even if PureFrame or your PC crashes mid-game: the session is saved to disk, and the next start resumes paused apps and undoes the rest.

## What's kept, what goes

| Kept, always | Closed (reopened after) | Paused (resumed after) |
|---|---|---|
| The game and everything it started | Chromium browsers: Chrome, Edge, Brave, Opera, Vivaldi (tabs come back) | Terminals, PowerShell, VMs |
| Windows' core: Explorer, the taskbar, the compositor | Discord, Teams, Zoom, Spotify (unless you tick "keep") | Archive and copy tools, installers, updaters |
| Antivirus and Windows Security | Word, Excel, VS Code, Photoshop, Firefox... (paused instead if they ask to save) | node, python, java and other runtimes |
| Anti-cheat (EAC, BattlEye, Vanguard, FACEIT...) | Tray apps: OneDrive, Dropbox, torrents, download managers... | |
| Launchers your games need (Steam, Epic, Battle.net...) | Windows extras: Search, Widgets, Phone Link (Windows restarts them on demand) | |
| Monitoring: MSI Afterburner, RTSS, HWiNFO, PresentMon, GPU overlays, Task Manager | Any other app or background process | |
| Drivers' helpers, audio, mouse/keyboard software, fan and RGB control, laptop control centers | | |
| VPNs and gaming network tools, accessibility tools | | |
| OBS and other streaming/recording tools, screenshot tools (on by default, can be turned off) | | |

Right-click any app in the dashboard to always keep, close or pause it, or to mark it as a game. Your choices win over the built-in rules, except for security software and anti-cheat, which are always kept.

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
2. Run it. Nothing to install; .NET is built in.
3. Say **Yes** when it asks to start automatically. It then opens hidden in the tray whenever you sign in to Windows.
4. Start a game. It's detected and boosted on its own.

Windows SmartScreen may warn the first time because the exe isn't code-signed. Click **More info**, then **Run anyway**. The full source is here if you'd rather build it yourself.

PureFrame runs as a normal user by default. Apps that run as admin can only be closed if PureFrame runs as admin too: use the **Restart as admin** link at the bottom of the dashboard.

**Hotkey:** `Ctrl + Alt + Shift + B` boosts whatever game is in front (handy for games it doesn't recognize yet). Press it again to restore everything.

## Settings

Everything is in **Settings**, and stored in `%APPDATA%\PureFrame\config.json`:

- **Finding games:** which detection methods to use, and how much GPU load counts as "working hard".
- **While a game runs:** close or pause apps with a window, close or pause background apps, keep voice chat / music / streaming apps, reopen apps afterwards, and what to do with programs that start mid-game.
- **System tweaks:** game priority (Normal, Above normal, High), lower launcher priority, Windows power mode, pausing Windows services (admin), transparency and animations, efficiency mode for kept tools.
- **Your lists:** games, never games, always keep, always close, always pause. One exe per line.

The activity log is at `%LOCALAPPDATA%\PureFrame\pureframe.log`.

## Good to know

- **Only closing frees VRAM.** A paused app is frozen, but its graphics memory stays allocated until it exits. If an app you pause holds a lot of VRAM, put it on your close list.
- **Paused apps look frozen.** If you alt-tab to one mid-game it shows "Not responding". That's expected; it wakes up when the game closes, or right away if you press Restore.
- **Anti-cheat friendly.** PureFrame never touches the game's memory or files, never injects anything and never closes anti-cheat. It only sets the game's priority, which some anti-cheats block (harmless, it just won't change).
- **Nothing permanent.** Services are paused, never disabled; settings are switched back; Windows Defender and security software are never touched. If PureFrame or the PC crashes mid-game, the next start puts it all back. No "RAM cleaner" that just empties the file cache.
- **Run it as admin for the full effect.** Without admin, Windows services and apps that run as admin are left alone. Tick "Start automatically with Windows" while running as admin and it starts as admin at every sign-in, with no prompt.
- **Some VRAM always stays in use.** Windows' desktop compositor (dwm.exe) needs a few hundred MB for your screen, more on high-resolution or high-refresh displays, and the driver keeps some for itself. That part can't be freed by any app, and it's shown separately on the VRAM card.

## Build from source

You need the [.NET 8 SDK](https://dotnet.microsoft.com/download/dotnet/8.0).

```powershell
git clone https://github.com/Nightwolves597/PureFrame.git
cd PureFrame
dotnet test
dotnet publish src/PureFrame -c Release -r win-x64 --self-contained -p:PublishSingleFile=true -p:IncludeNativeLibrariesForSelfExtract=true -p:EnableCompressionInSingleFile=true -o publish
```

`publish\PureFrame.exe` is the whole app. Pushing a tag like `v1.0.0` makes GitHub Actions build x64 and ARM64 releases automatically.

```
src/PureFrame.Core/    Rules and decisions (no Windows APIs, fully unit tested)
  KnownProcesses.cs    The built-in lists: what's a launcher, an overlay, anti-cheat...
  Classifier.cs        What a process is and what happens to it
  PlanBuilder.cs       The process-tree logic: groups, inheritance, safety
  GameDetector.cs      How games are spotted
src/PureFrame/         The Windows app
  Platform/            Process scanning, GPU/VRAM counters, pause/close/reopen, power mode
  Engine/              The background engine that ties it together
  UI/                  Dashboard, settings, tray icon, hotkey
tests/                 Unit tests, and smoke.ps1, which runs the real app on Windows in CI
```

## Versions

See the [changelog](CHANGELOG.md) for what changed in each version.

## Contributing

The most useful contribution is teaching PureFrame about more apps. If something gets closed that shouldn't (a peripheral tool, a launcher, an overlay), or a game isn't detected, add it to the right list in [`KnownProcesses.cs`](src/PureFrame.Core/KnownProcesses.cs), add a test if it's a new kind of rule, and open a pull request.

## License

[MIT](LICENSE)
