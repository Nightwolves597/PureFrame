//! Your settings, stored as JSON in %APPDATA%\PureFrame\config.json. The same file version 1 used.

use super::Action;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Enforce {
    /// While a game runs, end background programs that start up on their own.
    BackgroundOnly,
    /// While a game runs, also close apps you open yourself.
    Everything,
    Off,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum GamePriority {
    Normal,
    AboveNormal,
    High,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum PowerMode {
    DontChange,
    BestPerformance,
}

/// Which of your lists an exe is on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum List {
    Games,
    NeverGames,
    Keep,
    Close,
    Pause,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Config {
    pub config_version: u32,

    // ---- finding games
    /// Off: nothing happens until you press Boost now or the hotkey.
    pub auto_boost: bool,
    pub auto_detect_games: bool,
    pub use_library_folders: bool,
    pub use_windows_game_list: bool,
    pub use_launcher_children: bool,
    pub use_fullscreen_heuristic: bool,
    pub fullscreen_gpu_threshold: i32,
    pub detection_delay_seconds: i32,
    pub game_exit_grace_seconds: i32,

    // ---- what happens to other programs
    pub windowed_apps: Action,
    pub background_apps: Action,
    pub keep_voice_chat: bool,
    pub keep_media_players: bool,
    pub keep_streaming_apps: bool,
    pub keep_launchers: bool,
    pub keep_monitoring: bool,
    /// Control centers and drivers' helpers: fans, RGB, audio, mouse and keyboard software.
    pub keep_hardware_tools: bool,
    pub force_close_stubborn_apps: bool,
    pub close_timeout_seconds: i32,
    pub reopen_apps_after_game: bool,
    /// Also reopen what had no window: tray apps, sync tools and other background programs.
    pub reopen_background_apps: bool,
    /// Reopened apps start on the taskbar instead of on top of everything.
    pub reopen_minimized: bool,
    pub trim_paused_apps_memory: bool,
    pub enforce: Enforce,
    /// Close editors, Office and other browsers too (like clicking X). Anything that asks to save is paused instead.
    pub close_work_apps: bool,
    /// End Windows search, widgets, Phone Link and similar background parts of Windows during games.
    pub close_windows_extras: bool,

    // ---- system tweaks during a game
    pub game_priority: GamePriority,
    pub lower_launcher_priority: bool,
    pub power_mode: PowerMode,
    /// Stop Windows services a game doesn't need (indexing, telemetry, updates...). Needs admin. Restarted after.
    pub stop_windows_services: bool,
    /// Stop every other part of Windows too, except what it needs to keep running. Needs admin for the services.
    pub strip_windows: bool,
    /// Close Explorer: no taskbar, desktop or Windows key until the game closes.
    pub close_taskbar: bool,
    pub turn_off_visual_effects: bool,
    /// Pause Game Bar's background recording (it keeps a rolling video buffer on the GPU).
    pub pause_game_recording: bool,
    pub trim_kept_tools_memory: bool,
    pub efficiency_mode_for_kept_tools: bool,

    // ---- app behavior
    /// Stay hidden even when you open PureFrame yourself. (Starting with Windows is always hidden.)
    pub start_minimized: bool,
    /// Whether you've been asked about starting with Windows. It stays off until you say yes.
    pub asked_auto_start: bool,
    /// Ask GitHub once a day whether there's a newer version. Off: only when you press the button.
    pub check_for_updates: bool,
    pub show_notifications: bool,
    pub show_windows_processes: bool,

    // ---- your lists (executable names, like "discord.exe")
    pub games: Vec<String>,
    pub never_games: Vec<String>,
    pub always_keep: Vec<String>,
    pub always_close: Vec<String>,
    pub always_pause: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            config_version: 3,
            auto_boost: true,
            auto_detect_games: true,
            use_library_folders: true,
            use_windows_game_list: true,
            use_launcher_children: true,
            use_fullscreen_heuristic: true,
            fullscreen_gpu_threshold: 15,
            detection_delay_seconds: 4,
            game_exit_grace_seconds: 8,
            windowed_apps: Action::Close,
            background_apps: Action::Close,
            keep_voice_chat: false,
            keep_media_players: false,
            keep_streaming_apps: true,
            keep_launchers: true,
            keep_monitoring: true,
            keep_hardware_tools: true,
            force_close_stubborn_apps: false,
            close_timeout_seconds: 6,
            reopen_apps_after_game: true,
            reopen_background_apps: true,
            reopen_minimized: true,
            trim_paused_apps_memory: true,
            enforce: Enforce::BackgroundOnly,
            close_work_apps: true,
            close_windows_extras: true,
            game_priority: GamePriority::AboveNormal,
            lower_launcher_priority: true,
            power_mode: PowerMode::BestPerformance,
            stop_windows_services: true,
            strip_windows: true,
            close_taskbar: true,
            turn_off_visual_effects: true,
            pause_game_recording: true,
            trim_kept_tools_memory: true,
            efficiency_mode_for_kept_tools: true,
            start_minimized: false,
            asked_auto_start: false,
            check_for_updates: false,
            show_notifications: true,
            show_windows_processes: false,
            games: vec![],
            never_games: vec![],
            always_keep: vec![],
            always_close: vec![],
            always_pause: vec![],
        }
    }
}

impl Config {
    /// Turns "Discord" or " DISCORD.EXE " into "discord.exe".
    pub fn exe_name(raw: &str) -> String {
        let s = raw.trim().trim_matches('"').trim();
        let s = s.rsplit(['\\', '/']).next().unwrap_or(s).to_lowercase();
        if s.is_empty() || s.contains('.') { s } else { s + ".exe" }
    }

    /// Cleans lists and clamps numbers into sensible ranges.
    pub fn normalize(&mut self) {
        if self.config_version < 2 {
            // Version 1 hid the window by default, so opening the app looked like nothing happened.
            self.start_minimized = false;
        }
        if self.config_version < 3 {
            // Off by default before 2.4, and every setting is written to the file, so it would stay off for everyone.
            self.close_taskbar = true;
            self.config_version = 3;
        }
        for l in [&mut self.games, &mut self.never_games, &mut self.always_keep, &mut self.always_close, &mut self.always_pause] {
            *l = l.iter().map(|s| Self::exe_name(s)).filter(|s| !s.is_empty()).collect();
            l.sort();
            l.dedup();
        }
        self.fullscreen_gpu_threshold = self.fullscreen_gpu_threshold.clamp(1, 100);
        self.detection_delay_seconds = self.detection_delay_seconds.clamp(0, 60);
        self.game_exit_grace_seconds = self.game_exit_grace_seconds.clamp(2, 120);
        self.close_timeout_seconds = self.close_timeout_seconds.clamp(1, 30);
        if self.windowed_apps == Action::Keep {
            self.windowed_apps = Action::Close;
        }
        if self.background_apps == Action::Keep {
            self.background_apps = Action::Close;
        }
    }

    pub fn list(&self, l: List) -> &Vec<String> {
        match l {
            List::Games => &self.games,
            List::NeverGames => &self.never_games,
            List::Keep => &self.always_keep,
            List::Close => &self.always_close,
            List::Pause => &self.always_pause,
        }
    }

    fn list_mut(&mut self, l: List) -> &mut Vec<String> {
        match l {
            List::Games => &mut self.games,
            List::NeverGames => &mut self.never_games,
            List::Keep => &mut self.always_keep,
            List::Close => &mut self.always_close,
            List::Pause => &mut self.always_pause,
        }
    }

    pub fn remove(&mut self, exe: &str, l: List) {
        let n = Self::exe_name(exe);
        self.list_mut(l).retain(|x| *x != n);
    }

    /// Puts an exe on a list. It can only be on one of keep / close / pause, and on one of games / never games.
    pub fn add(&mut self, exe: &str, l: List) {
        let rivals: &[List] = match l {
            List::Games | List::NeverGames => &[List::Games, List::NeverGames],
            _ => &[List::Keep, List::Close, List::Pause],
        };
        for r in rivals {
            self.remove(exe, *r);
        }
        self.list_mut(l).push(Self::exe_name(exe));
        self.normalize();
    }

    /// Back to the built-in rule for keep / close / pause.
    pub fn clear_rule(&mut self, exe: &str) {
        for l in [List::Keep, List::Close, List::Pause] {
            self.remove(exe, l);
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        let mut c: Config = serde_json::from_str(json.trim_start_matches('\u{feff}'))?;
        c.normalize();
        Ok(c)
    }

    /// Loads the settings, or returns defaults. A broken file is kept as .bak, never silently lost.
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Err(_) => Config::default(),
            Ok(text) => Config::from_json(&text).unwrap_or_else(|_| {
                let _ = std::fs::copy(path, path.with_extension("json.bak"));
                Config::default()
            }),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        write_safely(path, &self.to_json())
    }
}

/// Writes next to the file first, so a crash halfway can't leave half a file.
pub fn write_safely(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exe_names_are_normalized() {
        for (raw, want) in [
            ("Discord", "discord.exe"),
            ("  DISCORD.EXE ", "discord.exe"),
            (r"C:\Program Files\Foo\Bar App.exe", "bar app.exe"),
            ("\"spotify\"", "spotify.exe"),
            ("  ", ""),
        ] {
            assert_eq!(Config::exe_name(raw), want);
        }
    }

    #[test]
    fn settings_survive_a_save() {
        let mut c = Config { keep_voice_chat: true, windowed_apps: Action::Suspend, game_priority: GamePriority::High, ..Default::default() };
        c.add("Spotify", List::Keep);
        c.add("mygame", List::Games);
        let back = Config::from_json(&c.to_json()).unwrap();
        assert_eq!(back, c);
        assert!(c.to_json().contains("\"WindowedApps\": \"Suspend\""));
        assert!(back.always_keep.contains(&"spotify.exe".into()));
    }

    #[test]
    fn settings_from_version_1_are_read() {
        // Written by 1.2.2.
        let c = Config::from_json(
            r#"{"ConfigVersion":2,"AutoDetectGames":true,"FullscreenGpuThreshold":25,"WindowedApps":"Suspend","Enforce":"Everything",
            "GamePriority":"High","PowerMode":"DontChange","AskedAutoStart":true,"Games":["mygame.exe"],"AlwaysClose":["foo.exe"]}"#,
        )
        .unwrap();
        assert_eq!((c.fullscreen_gpu_threshold, c.windowed_apps, c.enforce), (25, Action::Suspend, Enforce::Everything));
        assert_eq!((c.game_priority, c.power_mode, c.asked_auto_start), (GamePriority::High, PowerMode::DontChange, true));
        assert_eq!((c.games.len(), c.always_close.len()), (1, 1));
        assert!(c.stop_windows_services); // not in the file: the default
    }

    #[test]
    fn an_exe_lives_on_only_one_rule_list() {
        let mut c = Config::default();
        c.add("discord", List::Keep);
        c.add("discord", List::Close);
        assert!(c.always_keep.is_empty());
        assert_eq!(c.always_close, ["discord.exe"]);
        c.add("discord", List::NeverGames);
        assert_eq!(c.always_close, ["discord.exe"]);
        c.clear_rule("discord");
        assert!(c.always_close.is_empty());
    }

    #[test]
    fn a_broken_file_falls_back_to_defaults_and_is_kept() {
        let dir = std::env::temp_dir().join(format!("pf-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(&path, "{ this is not json").unwrap();
        assert_eq!(Config::load(&path), Config::default());
        assert!(dir.join("config.json.bak").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn closing_the_desktop_turns_on_once_but_your_own_choice_sticks() {
        assert!(Config::default().close_taskbar);
        assert!(Config::from_json(r#"{"ConfigVersion":2,"CloseTaskbar":false}"#).unwrap().close_taskbar);
        let mut c = Config::from_json(r#"{"ConfigVersion":2}"#).unwrap();
        c.close_taskbar = false;
        assert!(!Config::from_json(&c.to_json()).unwrap().close_taskbar);
    }

    #[test]
    fn old_hidden_by_default_setting_is_dropped_once_but_your_own_choice_sticks() {
        assert!(!Config::from_json(r#"{"ConfigVersion":1,"StartMinimized":true}"#).unwrap().start_minimized);
        assert!(Config::from_json(r#"{"ConfigVersion":2,"StartMinimized":true}"#).unwrap().start_minimized);
    }
}
