//! What's on the Settings page, in order.

use crate::core::config::{Enforce, GamePriority, PowerMode};
use crate::core::{Action, Config};

pub enum Item {
    Section(&'static str),
    Toggle(&'static str, &'static str, fn(&mut Config) -> &mut bool),
    /// Title, explanation, the choices, which one is on, picking one.
    Choice(&'static str, &'static str, &'static [&'static str], fn(&Config) -> usize, fn(&mut Config, usize)),
    /// Title, explanation, unit, lowest, highest, step.
    Number(&'static str, &'static str, &'static str, i32, i32, i32, fn(&mut Config) -> &mut i32),
}
use Item::*;

const CLOSE_OR_PAUSE: &[&str] = &["Close", "Pause"];
fn action(i: usize) -> Action {
    if i == 1 { Action::Suspend } else { Action::Close }
}

pub static ITEMS: &[Item] = &[
    Section("When a game starts"),
    Choice("Apps with a window", "Closing frees RAM and video memory. Pausing keeps them exactly as they are, but only frees RAM.",
        CLOSE_OR_PAUSE, |c| (c.windowed_apps == Action::Suspend) as usize, |c, i| c.windowed_apps = action(i)),
    Choice("Background and tray apps", "Updaters, sync tools and everything else you can't see.",
        CLOSE_OR_PAUSE, |c| (c.background_apps == Action::Suspend) as usize, |c, i| c.background_apps = action(i)),
    Toggle("Close editors, Office and other browsers too", "Like clicking X. If one asks to save, it's paused instead and nothing is lost.", |c| &mut c.close_work_apps),
    Toggle("Close Windows search, widgets and Phone Link", "Windows opens them again the next time you use them.", |c| &mut c.close_windows_extras),
    Toggle("Force apps that refuse to close", "Off: they're paused instead. Apps asking to save are never forced.", |c| &mut c.force_close_stubborn_apps),
    Choice("Programs that start during the game", "Everything also closes apps you open yourself while playing.",
        &["Close background ones", "Close everything", "Leave them"],
        |c| match c.enforce { Enforce::BackgroundOnly => 0, Enforce::Everything => 1, Enforce::Off => 2 },
        |c, i| c.enforce = [Enforce::BackgroundOnly, Enforce::Everything, Enforce::Off][i]),
    Number("Time an app gets to close", "", "s", 1, 30, 1, |c| &mut c.close_timeout_seconds),

    Section("Keep running"),
    Toggle("Voice chat", "Discord, TeamSpeak, Teams, Zoom.", |c| &mut c.keep_voice_chat),
    Toggle("Music players", "Spotify, Apple Music, VLC.", |c| &mut c.keep_media_players),
    Toggle("Streaming and recording", "OBS, Medal, screenshot tools. Closing them would end your stream.", |c| &mut c.keep_streaming_apps),

    Toggle("Game launchers", "Steam, Epic, Battle.net. Off: closed too, except the one that started your game.", |c| &mut c.keep_launchers),
    Toggle("Monitoring and overlays", "MSI Afterburner, HWiNFO, NVIDIA overlay.", |c| &mut c.keep_monitoring),
    Toggle("Control centers", "Fans, RGB, audio, mouse and keyboard software. Off: custom fan curves and key bindings may stop.", |c| &mut c.keep_hardware_tools),

    Section("When the game closes"),
    Toggle("Reopen what was closed", "Windows first, then your apps one at a time. Chrome, Edge, Brave and similar come back with their tabs.", |c| &mut c.reopen_apps_after_game),
    Toggle("Open them minimized", "They wait on the taskbar instead of covering your screen.", |c| &mut c.reopen_minimized),
    Toggle("Also reopen background and tray apps", "Off: they come back the next time you restart or open them.", |c| &mut c.reopen_background_apps),
    Number("Wait before bringing things back", "So a launcher handing over to the real game doesn't end the boost.", "s", 2, 120, 1, |c| &mut c.game_exit_grace_seconds),

    Section("Windows, while you play"),
    Toggle("Pause Windows services", "Search indexing, telemetry, Windows Update, printing and more. Needs admin.", |c| &mut c.stop_windows_services),
    Toggle("Stop more of Windows", "Windows AI, mail sync, contacts, scanners and other small ones. Wi-Fi, Bluetooth and network are never touched.", |c| &mut c.strip_windows),
    Toggle("Close the taskbar and desktop", "Open folders close, and the Windows key and volume keys may stop working until the game ends. Ctrl+Alt+Shift+B brings it all back.", |c| &mut c.close_taskbar),
    Toggle("Turn off transparency and animations", "Less work for the graphics card.", |c| &mut c.turn_off_visual_effects),
    Toggle("Pause Game Bar's background recording", "It keeps a rolling video on your graphics card. Clips you start yourself still work.", |c| &mut c.pause_game_recording),
    Choice("Power mode", "", &["Leave it", "Best performance"],
        |c| (c.power_mode == PowerMode::BestPerformance) as usize,
        |c, i| c.power_mode = [PowerMode::DontChange, PowerMode::BestPerformance][i]),
    Choice("Your game's CPU priority", "", &["Normal", "Above normal", "High"], |c| c.game_priority as usize,
        |c, i| c.game_priority = [GamePriority::Normal, GamePriority::AboveNormal, GamePriority::High][i]),
    Toggle("Lower launchers' priority", "Steam, Epic and others keep running but get less CPU time.", |c| &mut c.lower_launcher_priority),
    Toggle("Efficiency mode for launchers and control centers", "Stops them causing CPU spikes. Never used on audio, mouse or keyboard tools.", |c| &mut c.efficiency_mode_for_kept_tools),
    Toggle("Move launchers' memory out of RAM", "Windows brings it back if they need it.", |c| &mut c.trim_kept_tools_memory),
    Toggle("Move paused apps out of RAM", "Windows brings it back when they resume.", |c| &mut c.trim_paused_apps_memory),

    Section("Finding games"),
    Toggle("Boost automatically", "Off: nothing happens until you press Boost now or Ctrl+Alt+Shift+B.", |c| &mut c.auto_boost),
    Toggle("Find games by itself", "Off: only programs on your Games list start a boost.", |c| &mut c.auto_detect_games),
    Toggle("Installed by a game store", "Steam, Epic, GOG, Xbox, Riot, EA, Ubisoft and more.", |c| &mut c.use_library_folders),
    Toggle("Recognized by Windows", "The list Game Bar and Game Mode use.", |c| &mut c.use_windows_game_list),
    Toggle("Started by a game launcher", "", |c| &mut c.use_launcher_children),
    Toggle("Fullscreen and working the graphics card", "Catches games from anywhere else. Browsers and video players never count.", |c| &mut c.use_fullscreen_heuristic),
    Number("How hard it has to work", "", "%", 5, 100, 5, |c| &mut c.fullscreen_gpu_threshold),

    Section("PureFrame"),
    Toggle("Look for updates once a day", "Asks GitHub for the newest version when you open this window. Off: only when you press Check for updates.", |c| &mut c.check_for_updates),
    Toggle("Show notifications", "", |c| &mut c.show_notifications),
    Toggle("Stay in the tray when I open it", "Starting with Windows is always hidden, whatever this says.", |c| &mut c.start_minimized),
];
