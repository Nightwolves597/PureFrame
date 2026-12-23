//! Decides what each process is and what should happen to it during a game.

use super::{known, Action, Category, Config, Context, Proc};
use std::collections::HashSet;

pub struct Classifier {
    pub cfg: Config,
    keep: HashSet<String>,
    close: HashSet<String>,
    pause: HashSet<String>,
}

impl Classifier {
    pub fn new(cfg: &Config) -> Self {
        let set = |l: &[String]| l.iter().map(|s| Config::exe_name(s)).collect();
        Classifier { keep: set(&cfg.always_keep), close: set(&cfg.always_close), pause: set(&cfg.always_pause), cfg: cfg.clone() }
    }

    /// The category of a process on its own, without looking at its parents.
    pub fn classify(&self, p: &Proc, ctx: &Context) -> (Category, &'static str) {
        use Category::*;
        let n = p.lower();
        if p.pid == 0 || p.pid == 4 || n.trim().is_empty() {
            return (Critical, "Windows kernel");
        }
        if p.pid == ctx.own_pid {
            return (Own, "This app");
        }
        if ctx.games.contains(&p.pid) {
            return (Game, "Running game");
        }
        if p.session != ctx.session {
            return (Critical, "System service");
        }

        // Safety lists come first and can't be overridden.
        if self.cfg.strip_windows && known::is_windows_on_demand(n) {
            return (WindowsExtra, "Part of Windows that waits in RAM. It comes back when you use it");
        }
        if known::is_critical(n) {
            return (Critical, "Part of Windows");
        }
        if known::is_security(n) {
            return (Security, "Security software");
        }
        if known::is_anti_cheat(n) {
            return (AntiCheat, "Anti-cheat");
        }

        // Your own lists.
        if !(self.keep.is_empty() && self.close.is_empty() && self.pause.is_empty()) {
            let listed = Config::exe_name(n); // a few programs have no ".exe"; the lists always do
            if self.keep.contains(&listed) {
                return (UserKeep, "On your keep list");
            }
            if self.close.contains(&listed) {
                return (UserClose, "On your close list");
            }
            if self.pause.contains(&listed) {
                return (UserPause, "On your pause list");
            }
        }

        // Built-in knowledge.
        let close_work = self.cfg.close_work_apps;
        if known::is_windows_extra(n) {
            (WindowsExtra, "Part of Windows a game doesn't need. It comes back by itself")
        } else if known::is_launcher(n, p.path_lower()) {
            (Launcher, "Game launcher, games need it")
        } else if known::is_monitoring(n) {
            (Monitoring, "Monitoring or overlay")
        } else if known::is_hardware(n) {
            (Hardware, "Audio, input, cooling or RGB")
        } else if known::is_network(n) {
            (Network, "Internet, Bluetooth or VPN")
        } else if known::is_accessibility(n) {
            (Accessibility, "Accessibility tool")
        } else if known::is_streaming(n) {
            (Streaming, "Streaming or recording")
        } else if known::is_voice_chat(n) {
            (VoiceChat, "Voice chat")
        } else if known::is_media(n) {
            (Media, "Music or video player")
        } else if known::is_chromium(n) {
            (Browser, "Browser. Its tabs come back after")
        } else if known::is_other_browser(n) {
            (BrowserNoRestore, if close_work { "Browser. It keeps your session" } else { "Browser. Paused so tabs aren't lost" })
        } else if known::is_pause_only(n) {
            (PauseOnly, "Paused so nothing breaks halfway")
        } else if known::is_work_app(n) {
            (WorkApp, if close_work { "Paused instead if it asks to save" } else { "May have unsaved work" })
        } else if known::is_runtime(n) {
            (Runtime, "Script or developer runtime")
        } else if known::looks_like_installer(n) {
            (Installer, "Installer or updater, paused so it can't break")
        } else if !p.accessible {
            (NoAccess, "No permission. Run PureFrame as admin to manage it")
        } else if p.window {
            (App, "Open app")
        } else {
            (Background, "Background or tray app")
        }
    }

    /// The action for a category, before looking at parents.
    pub fn action_for(&self, c: Category, p: &Proc) -> Action {
        use Category::*;
        let c_ = &self.cfg;
        let by_window = if p.window { c_.windowed_apps } else { c_.background_apps };
        let keep_or = |keep: bool| if keep { Action::Keep } else { by_window };
        match c {
            Launcher => keep_or(c_.keep_launchers),
            Monitoring => keep_or(c_.keep_monitoring),
            Hardware => keep_or(c_.keep_hardware_tools),
            Streaming => keep_or(c_.keep_streaming_apps),
            VoiceChat => keep_or(c_.keep_voice_chat),
            Media => keep_or(c_.keep_media_players),
            UserClose => Action::Close,
            UserPause | Runtime | PauseOnly | Installer => Action::Suspend,
            WorkApp | BrowserNoRestore => {
                if c_.close_work_apps { Action::Close } else { Action::Suspend }
            }
            WindowsExtra => {
                if c_.close_windows_extras { Action::Close } else { Action::Keep }
            }
            Browser | App => c_.windowed_apps,
            Background => c_.background_apps,
            _ => Action::Keep,
        }
    }
}

/// Whether children of a kept process are kept too. Games, launchers, overlays, drivers' helpers etc. pass
/// "keep" down to whatever they start. Windows and the shell do not (everything descends from them).
pub fn passes_keep_to_children(c: Category, a: Action) -> bool {
    a == Action::Keep && !matches!(c, Category::Critical | Category::NoAccess | Category::WindowsExtra)
}
