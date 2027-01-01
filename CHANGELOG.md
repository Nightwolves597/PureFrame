# Changelog

## 2.4.1

**Fixed**
- **The taskbar could stay away after a game.** If Explorer got stuck halfway through closing, PureFrame kept waiting for it and never started a new one. Now a stuck one is ended and replaced within a few seconds.

## 2.4.0 (2026-12-26)

**Changed**
- **The taskbar and desktop close while you play.** This used to be off unless you turned it on. It's now on for everyone, including after an update. Open folder windows close with it. To keep them, turn off **Close the taskbar and desktop** in Settings.
- **Windows comes back first, right away.** When the game ends or you press Restore, the taskbar, desktop and Windows services all start at once. Services used to wait until the last app was open.
- **Your apps come back more slowly.** The first one waits until Windows has calmed down, and there are at least 3 seconds between two apps.
- If you press Boost now and then start a game, the taskbar and desktop close once the game is running.

## 2.3.0 (2026-12-24)

**New**
- **Check for updates**, at the bottom left. It finds the newest version on GitHub, downloads it, checks that it's exactly the published file, replaces itself and restarts. Your settings, shortcuts and automatic start stay as they are. PureFrame only goes online when you press it, or once a day if you turn that on in Settings.
- **Boost automatically** switch at the bottom left. Off, nothing happens until you press Boost now or the hotkey.

**Changed**
- **Opening PureFrame just opens it.** It no longer turns on Start with Windows by itself, it asks once. And if a game is already running when you open it, that game is left alone until you press Boost now.

**Fixed**
- **The taskbar sometimes didn't come back after a game.** If Explorer took longer than 6 seconds to close, PureFrame thought it had stayed open and never brought it back. Now it always checks, tries several ways, keeps trying until the taskbar really works, and remembers it even if your PC restarts.
- If the taskbar is ever missing, Ctrl+Alt+Shift+B brings it back.

## 2.2.1 (2026-12-23)

**If you have 2.2.0, please update.**

**Fixed**
- **Wi-Fi and Bluetooth are never touched.** 2.2.0 stopped every Windows service it didn't know to be needed, and that could include small ones that belong to Wi-Fi Direct, Bluetooth and finding devices. One person's network adapter stopped working after using it. Now it's the other way around: only services on [a checked list of useless ones](src/core/services.rs) stop, and anything that isn't on it keeps running.
- Internet and Bluetooth services, including the ones from Intel, Realtek, MediaTek and Killer, are locked. Not even your own close list can stop them.
- The Windows network troubleshooter works during a game again.

**New**
- If your connection drops during a game, PureFrame starts every Windows service it had stopped right away and leaves them alone until the next game.

If your Wi-Fi is missing after 2.2.0, restart your PC. Services are only stopped, never disabled, so Windows starts them again.

## 2.2.0 (2026-12-23)

**New**
- **Only what Windows needs.** During a game, PureFrame used to stop a fixed list of Windows services. Now it knows what Windows needs (sound, internet, input, screen, sign-in, security, Xbox and game services) and stops the rest of Windows' own services. The Start menu, lock screen and similar parts that wait in RAM are closed too. On a clean Windows 11 test machine, this and closing the taskbar took RAM in use from 3.2 GB to 2.8 GB. Services need PureFrame to run as admin. Turn it off with **Stop everything Windows doesn't need** in Settings.
- **Close the taskbar and desktop too** (off unless you turn it on). Frees what Explorer uses. If PureFrame ever stops in the middle of a game, a small second copy brings your desktop back.
- Services that start themselves again during a game, like Windows Update, are stopped again.
- The activity log says how much RAM the whole PC used before and after.

**Fixed**
- **ARM PCs:** PureFrame crashed when a game started, because of a mistake in how it switched the power mode.

## 2.1.2 (2026-12-22)

**Fixed**
- **RAM showed less than what's in the PC.** On a 16 GB laptop with built-in graphics it could say 13 GB, because that's all Windows can use. It now shows the full 16 GB and how much of it the hardware reserves. The Usage page lists it too.

## 2.1.1 (2026-12-22)

**Fixed**
- **Coming back from a game no longer floods your PC.** Every closed app used to reopen at almost the same moment. Now they come back one at a time, and the next one waits until the last has settled. They open minimized, so nothing covers your screen or takes over your keyboard. Windows services start after the apps.

**New**
- Home shows how far along it is, with a button to skip the rest. Starting another game pauses it until that one closes.
- Settings: open apps minimized or not, and whether background and tray apps come back at all.

## 2.1.0 (2026-12-22)

**New**
- **Close any app now.** Every app on the Home page has an X that closes it right away, including the ones PureFrame keeps. If it asks to save, it stays open so you can answer. Only Windows itself, antivirus and anti-cheat can't be closed.
- **Big readings.** RAM, CPU, GPU and VRAM are now the largest thing on the Home page. Click one to list what's using it the most.
- **Stop keeping whole groups.** Settings can now also close game launchers, monitoring tools and overlays, and control centers when a game starts. The launcher that started your game always stays.
- The menu of an app says more clearly what each choice does.

## 2.0.0 (2026-12-22)

Rewritten from scratch in Rust. It does the same job with a fraction of the resources, in a new window.

| Hidden in the tray, on the same PC | 1.2.2 | 2.0.0 |
|---|---|---|
| RAM | 50 MB | 1 MB |
| CPU time per second | 2.3 ms | 0.8 ms |
| Download | 63 MB | 1 MB |

(Measured by the automatic test on GitHub's Windows machine. Every build measures it again.)

**New**
- **New window.** Home shows how much RAM and video memory your next game gets back, with every running app under it. Usage, your lists, settings and the activity log are pages in the same window instead of separate ones. It's drawn without the graphics card, and closing it frees everything it used.
- **Starts by itself.** Automatic start is on from the first time you open PureFrame, and it tells you so. If you said no before, it stays off. The switch is at the bottom left.
- **Updating is just opening the new version.** It closes the old one, puts back anything that one had closed, and takes over automatic start.
- Click an app to choose what happens to it. Before, that needed a right-click.
- Sharp on high-resolution screens, also when moving between screens.
- Works with the keyboard (Tab, Enter, arrows) and with screen readers.

**Changed**
- Checking for games takes one Windows call instead of opening every process, and is skipped when nothing changed.
- GPU counters are only read while the window is open or something might be a game, and are closed the rest of the time.
- Settings are saved the moment you change them.
- Your settings and lists from version 1 are kept.

**Fixed**
- The tray icon could be missing when Windows was slow to show the taskbar at sign-in.

## 1.2.2 (2026-12-22)

PureFrame can now be there for every game without you opening it.

**New**
- **Automatic start.** The first time you open PureFrame it asks if it should start by itself. Say yes and it opens hidden in the tray when you sign in to Windows, then boosts as soon as it detects a game. There's a checkbox for it on the main window too.
- Releases include a plain .exe, so there's nothing to unzip.

**Fixed**
- Automatic start kept opening the old version after you downloaded a new one, and stopped working if you moved the exe. It now follows the copy you opened last.
- The setting showed as on even when PureFrame was switched off in Task Manager's startup apps.

## 1.2.1 (2026-12-22)

Bug fixes and a new usage breakdown. Every build now also runs the real app on a Windows machine, start to finish.

**New**
- **Usage breakdown** window (button at the top, or click the CPU, Memory or Video memory card). It splits CPU, RAM or video memory by kind of program (game, launchers, Windows, browsers, apps to close and so on), then program by program, with what happens to each when a game starts and its share of the total. Windows' own kernel and driver memory, the graphics driver's reserved video memory and free space are shown as their own pieces, so the bar always adds up. It updates live.

**Fixed**
- Apps reopened after a game ran at below-normal priority, inherited from PureFrame. They come back at normal priority.
- Opening PureFrame yourself showed nothing but a tray icon. The window now opens (starting with Windows is still hidden).
- On PCs with two graphics cards (most gaming laptops), video memory of both was added together. Only the card games run on counts now.
- RAM per app counted shared memory again for every process. It's now the same number Task Manager shows (Windows 10 22H2 and later).
- Pausing Game Bar's background recording also switched off clips you record yourself. Those keep working now.
- The Usage breakdown legend was cut off when many kinds of program were running, and the bar could overflow.
- Windows' visual effects are switched before apps are paused, so Windows never waits on a paused app.
- Fullscreen games were spotted late because GPU load was read too rarely while deciding.
- An error while exiting could leave PureFrame running with no window and block the next start.
- A crash while Windows services are being stopped can no longer leave some of them off.
- Your keep, close and pause lists had no effect on programs whose file name doesn't end in .exe.
- Disabled buttons were unreadable, scroll bars were bright white, and the activity log missed the first lines.

**Removed**
- Parental controls and Connected Devices are no longer on the list of services to stop. Parental controls should never have been there.
- "Hide pop-up notifications": the switch it used isn't reliable, and Windows already turns on Do not disturb during games.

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
