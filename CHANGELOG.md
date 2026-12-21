# Changelog

## 1.2.1 (2026-12-21)

**New**
- **Usage breakdown** window (button at the top, or click the CPU, Memory or Video memory card). It splits CPU, RAM or video memory by kind of program (game, launchers, Windows, browsers, apps to close and so on), then program by program, with what happens to each when a game starts and its share of the total. Windows' own kernel and driver memory, the graphics driver's reserved video memory and free space are shown as their own pieces, so the bar always adds up. It updates live.

## 1.2.0 (2026-12-21)

More Windows features switched off while you play, and a fix for Restart as admin.

**New**
- Game Bar background recording is paused during a game (it keeps a rolling video buffer on the GPU). Applies to games started after the boost.
- Windows pop-up notifications are hidden during a game, and come back after.
- Kept launchers and control centers have their idle memory moved out of RAM when a game starts.
- More Windows services paused while you play: printer notifications, Connected Devices (nearby sharing), data usage, location, wallet, parental controls, diagnostics collector.
- Registry changes are saved with the session, so a crash can't leave them switched.

**Fixed**
- "Restart as admin" closed PureFrame but the admin copy stayed hidden in the tray, so it looked like nothing happened. The admin copy now opens its window.
- A normal copy can no longer be locked out by an admin copy: opening PureFrame while it runs as admin now shows its window instead of doing nothing, and says so if it can't.

## 1.1.0 (2026-12-21)

Closes almost everything a game doesn't need, and trims Windows itself.

**New**
- Editors, Office, Photoshop and Firefox are now closed (like clicking X) instead of paused, because only closing frees their VRAM. Anything that asks "Save changes?" is paused instead, so no work is lost. Turn off in Settings to pause them as before.
- Windows extras (Search, Widgets, Phone Link, Copilot) are closed during the game. Windows starts them again when you open them.
- Windows services a game doesn't need (search indexing, SysMain, telemetry, Windows Update, Delivery Optimization, printing, updaters) are paused while you play and started again after. Needs admin.
- Transparency and window animations are switched off during the game and put back after.
- Efficiency mode for kept launchers and laptop control centers, so they can't cause CPU spikes. Audio, input and overlay tools are excluded.
- PureFrame runs itself at low priority in efficiency mode and reads the GPU counters less often.
- The VRAM card splits usage into Apps, Windows and Driver, so you can see what can and can't be freed.
- "Start with Windows" starts PureFrame as admin at sign-in (no prompt) when it was enabled from an admin session.

**Fixed**
- Your always-close list now beats "started by a kept app" (for example `steamwebhelper.exe`).
- Defender's helper, laptop Fn-key tools and GlobalProtect VPN are kept instead of closed.
- Helpers of a closing editor (build tools, language servers) close with it.

## 1.0.0 (2026-12-21)

First release.

- Detects games automatically (launcher libraries, Windows' game list, launcher children, emulators, fullscreen apps working the GPU).
- Closes or pauses everything else when a game starts, keeps it clear while you play, and puts it all back when the game closes (browsers reopen with their tabs).
- Keeps the game, launchers, anti-cheat, antivirus, monitoring and overlay tools, drivers and device software, VPNs, and streaming tools.
- Dashboard with per-app CPU, RAM, VRAM and GPU; tray icon; Ctrl+Alt+Shift+B hotkey; keep / close / pause rules per app.
- Game priority and Best performance power mode during a game, undone after.
- Crash-safe: the session is saved to disk and restored on the next start.
