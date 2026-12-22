//! Everything changed while a game runs. Saved to disk the moment a boost starts and after every change, so if
//! PureFrame or the PC crashes mid-game, the next start resumes paused apps and undoes the rest. The file has the
//! same layout as version 1, so this version can also clean up after that one.

use super::known;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct ProcRef {
    pub pid: u32,
    pub start_time: i64,
    pub name: String,
}

impl ProcRef {
    pub fn key(&self) -> super::Key {
        (self.pid, self.start_time)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct PriorityChange {
    pub pid: u32,
    pub start_time: i64,
    pub name: String,
    pub original_priority_class: u32,
}

/// A registry number (under HKEY_CURRENT_USER) changed for the game. No original: it didn't exist.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct RegistryChange {
    pub path: String,
    pub name: String,
    pub original: Option<i32>,
}

/// An app PureFrame closed, with what it needs to reopen it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct ClosedApp {
    pub name: String,
    pub path: Option<String>,
    pub command_line: Option<String>,
    pub app_user_model_id: Option<String>,
    pub had_window: bool,
    pub restore_browser_session: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Session {
    pub game_name: String,
    pub reason: String,
    /// Started by hand with no game: ends only when you press Restore (or a game you start later closes).
    pub manual: bool,
    pub games: Vec<ProcRef>,
    pub suspended: Vec<ProcRef>,
    pub priorities: Vec<PriorityChange>,
    pub closed: Vec<ClosedApp>,
    /// How many apps were closed in all (including ones that aren't reopened afterwards).
    pub closed_total: u32,
    pub original_power_overlay: Option<String>,
    pub power_changed: bool,
    pub stopped_services: Vec<String>,
    /// Explorer was closed, so there's no taskbar or desktop until it's started again.
    pub taskbar_closed: bool,
    /// Transparency setting before the game (none: not changed).
    pub original_transparency: Option<i32>,
    pub original_animations: Option<bool>,
    pub efficiency: Vec<ProcRef>,
    pub registry_changes: Vec<RegistryChange>,
    /// RAM used by the apps that were closed or paused, measured just before.
    pub ram_freed: u64,
    /// Video memory used by the apps that were closed, measured just before.
    pub vram_freed: u64,
}

impl Session {
    pub fn load(path: &Path) -> Option<Session> {
        serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        super::config::write_safely(path, &serde_json::to_string_pretty(self).unwrap_or_default())
    }
}

// ------------------------------------------------------------------ reopening apps

const RESTORE_TABS: &str = "--restore-last-session";

fn filled(s: &Option<String>) -> Option<&str> {
    s.as_deref().filter(|x| !x.trim().is_empty())
}

pub fn should_reopen(a: &ClosedApp) -> bool {
    if known::should_not_relaunch(&a.name.to_lowercase()) || (filled(&a.path).is_none() && filled(&a.app_user_model_id).is_none()) {
        return false;
    }
    // Store apps that were only running in the background start by themselves when needed; opening them by app ID
    // would pop up their window. Background copies some apps leave running (Edge "startup boost") don't either.
    a.had_window || (filled(&a.app_user_model_id).is_none() && !a.command_line.as_ref().is_some_and(|c| c.contains("--no-startup-window")))
}

/// The command line to start the app again with.
pub fn reopen_command(a: &ClosedApp) -> String {
    let mut cmd = match filled(&a.command_line) {
        Some(c) => c.trim().to_string(),
        None => {
            let p = a.path.as_deref().unwrap_or("");
            if p.contains(' ') { format!("\"{p}\"") } else { p.to_string() }
        }
    };
    if a.restore_browser_session && !cmd.contains(RESTORE_TABS) {
        cmd = format!("{cmd} {RESTORE_TABS}");
    }
    cmd
}

/// What to bring back, in order: apps you were using first, background ones after. Each only once.
pub fn reopen_order(apps: &[ClosedApp], background_too: bool) -> Vec<ClosedApp> {
    let mut list: Vec<ClosedApp> = dedupe(apps).into_iter().filter(|a| should_reopen(a) && (a.had_window || background_too)).cloned().collect();
    list.sort_by_key(|a| !a.had_window); // keeps the order within both halves
    list
}

/// One entry per app: if the same app was closed twice (it restarted itself), reopen it once.
pub fn dedupe(apps: &[ClosedApp]) -> Vec<&ClosedApp> {
    let mut seen = HashSet::new();
    apps.iter().filter(|a| seen.insert(a.app_user_model_id.as_ref().or(a.path.as_ref()).unwrap_or(&a.name).to_lowercase())).collect()
}

/// The exe path at the start of a command line, quoted or not.
pub fn exe_from_command(cmd: &str) -> Option<&str> {
    let s = cmd.trim_start();
    if let Some(rest) = s.strip_prefix('"') {
        return rest.split_once('"').map(|x| x.0).filter(|x| !x.is_empty());
    }
    if let Some(i) = s.to_ascii_lowercase().find(".exe") {
        return Some(&s[..i + 4]);
    }
    s.split(' ').next().filter(|x| !x.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str) -> ClosedApp {
        ClosedApp { name: name.into(), path: Some(format!(r"C:\x\{name}")), ..Default::default() }
    }

    #[test]
    fn chromium_browsers_reopen_with_their_tabs() {
        let cmd = "\"C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe\" --profile-directory=Default";
        let a = ClosedApp { command_line: Some(cmd.into()), had_window: true, restore_browser_session: true, ..app("chrome.exe") };
        assert_eq!(reopen_command(&a), format!("{cmd} --restore-last-session"));
    }

    #[test]
    fn missing_command_line_falls_back_to_the_quoted_path() {
        let a = ClosedApp { path: Some(r"C:\Program Files\X\x.exe".into()), ..app("x.exe") };
        assert_eq!(reopen_command(&a), "\"C:\\Program Files\\X\\x.exe\"");
    }

    #[test]
    fn updaters_and_crash_reporters_are_not_reopened() {
        for (n, want) in [("GoogleUpdate.exe", false), ("OneDriveSetup.exe", false), ("crashpad_handler.exe", false), ("Spotify.exe", true)] {
            assert_eq!(should_reopen(&app(n)), want, "{n}");
        }
    }

    #[test]
    fn background_copies_of_browsers_and_store_apps_are_not_reopened() {
        let edge = ClosedApp { command_line: Some("msedge.exe --no-startup-window --win-session-start".into()), ..app("msedge.exe") };
        let phone = ClosedApp { app_user_model_id: Some("Microsoft.YourPhone_8wekyb3d8bbwe!App".into()), ..app("PhoneExperienceHost.exe") };
        let spotify = ClosedApp { app_user_model_id: Some("SpotifyAB!Spotify".into()), had_window: true, ..app("Spotify.exe") };
        assert_eq!([edge, phone, spotify].map(|a| should_reopen(&a)), [false, false, true]);
    }

    #[test]
    fn same_app_closed_twice_is_reopened_once() {
        assert_eq!(dedupe(&[app("onedrive.exe"), app("OneDrive.exe")]).len(), 1);
    }

    #[test]
    fn apps_with_a_window_come_back_first() {
        let shown = |n: &str| ClosedApp { had_window: true, ..app(n) };
        let all = [app("tray.exe"), shown("chrome.exe"), app("GoogleUpdate.exe"), shown("code.exe"), app("sync.exe")];
        let names = |l: Vec<ClosedApp>| l.into_iter().map(|a| a.name).collect::<Vec<_>>();
        assert_eq!(names(reopen_order(&all, true)), ["chrome.exe", "code.exe", "tray.exe", "sync.exe"]);
        assert_eq!(names(reopen_order(&all, false)), ["chrome.exe", "code.exe"]);
    }

    #[test]
    fn exe_is_read_from_a_command_line() {
        assert_eq!(exe_from_command("\"C:\\Program Files\\A\\a.exe\" --x"), Some(r"C:\Program Files\A\a.exe"));
        assert_eq!(exe_from_command(r"C:\Tools\b.exe /silent"), Some(r"C:\Tools\b.exe"));
        assert_eq!(exe_from_command(""), None);
    }

    #[test]
    fn a_session_left_by_version_1_can_be_undone() {
        let s: Session = serde_json::from_str(
            r#"{"StartedUtc":"2026-12-22T08:26:19.1Z","GameName":"x.exe","Reason":"r","Manual":false,"Games":[{"Pid":1,"StartTime":2,"Name":"x.exe"}],
            "Suspended":[{"Pid":5,"StartTime":133800000000000000,"Name":"code.exe"}],"Priorities":[{"OriginalPriorityClass":32,"Pid":1,"StartTime":2,"Name":"x.exe"}],
            "Closed":[{"Name":"discord.exe","Path":"C:\\d\\discord.exe","CommandLine":null,"AppUserModelId":null,"HadWindow":true,"RestoreBrowserSession":false}],
            "ClosedTotal":1,"OriginalPowerOverlay":"00000000-0000-0000-0000-000000000000","PowerChanged":true,"StoppedServices":["SysMain"],
            "OriginalTransparency":1,"OriginalAnimations":true,"Efficiency":[],"RegistryChanges":[{"Path":"Software\\X","Name":"B","Original":null}],
            "RamFreed":5,"VramFreed":6,"StartedFileTime":1}"#,
        )
        .unwrap();
        assert_eq!(s.suspended[0].start_time, 133800000000000000);
        assert_eq!((s.priorities[0].original_priority_class, s.closed[0].name.as_str()), (32, "discord.exe"));
        assert!(s.power_changed && s.registry_changes[0].original.is_none() && s.original_transparency == Some(1));
    }
}
