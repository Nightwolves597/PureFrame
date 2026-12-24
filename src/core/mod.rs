//! Rules and decisions. No Windows calls in here, so all of it is unit tested on any system.

pub mod classify;
pub mod config;
pub mod detect;
pub mod known;
pub mod plan;
pub mod services;
pub mod session;
pub mod update;
#[cfg(test)]
pub mod testing;

pub use classify::Classifier;
pub use config::Config;

use std::collections::HashSet;
use std::sync::Arc;

/// What kind of process this is, as far as PureFrame is concerned.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Category {
    /// Windows itself, services, the shell. Never touched.
    Critical,
    /// PureFrame.
    Own,
    Game,
    Launcher,
    Monitoring,
    Security,
    AntiCheat,
    /// Drivers' helpers, audio, input devices, cooling and RGB control.
    Hardware,
    /// VPNs and gaming network tools.
    Network,
    Accessibility,
    Streaming,
    VoiceChat,
    Media,
    UserKeep,
    UserClose,
    UserPause,
    /// Editors, Office, IDEs: things that may hold unsaved work.
    WorkApp,
    /// Chromium browsers. Closed, then reopened with their tabs restored.
    Browser,
    /// Browsers that can't restore tabs from the command line.
    BrowserNoRestore,
    /// Script and developer runtimes (node, python, java...). Paused, never ended.
    Runtime,
    /// Terminals, archivers, copy tools and VMs: always paused, never closed.
    PauseOnly,
    /// Installers and updaters: paused so they can't break halfway.
    Installer,
    /// Background parts of Windows a game doesn't need (search, widgets, Phone Link).
    WindowsExtra,
    /// Any other app with a visible window.
    App,
    /// Any other process with no visible window (tray apps, updaters, helpers).
    Background,
    /// A process PureFrame isn't allowed to open (usually one running as admin).
    NoAccess,
}

impl Category {
    /// Windows, PureFrame, antivirus and anti-cheat: never closed, whatever is asked.
    pub fn is_locked(self) -> bool {
        matches!(self, Category::Critical | Category::Own | Category::Security | Category::AntiCheat)
    }

    pub fn label(self) -> &'static str {
        use Category::*;
        match self {
            Critical => "Windows",
            Own => "PureFrame",
            Game => "Game",
            Launcher => "Launcher",
            Monitoring => "Monitoring",
            Security => "Security",
            AntiCheat => "Anti-cheat",
            Hardware => "Hardware",
            Network => "Network",
            Accessibility => "Accessibility",
            Streaming => "Streaming",
            VoiceChat => "Voice chat",
            Media => "Media",
            UserKeep => "Your keep list",
            UserClose => "Your close list",
            UserPause => "Your pause list",
            WorkApp => "Work app",
            Browser | BrowserNoRestore => "Browser",
            Runtime => "Runtime",
            PauseOnly => "Terminal or tool",
            Installer => "Updater",
            WindowsExtra => "Windows extra",
            App => "App",
            Background => "Background",
            NoAccess => "No access",
        }
    }
}

/// What happens to a process while a game runs. The names are also what the settings file uses.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Action {
    Keep,
    Close,
    Suspend,
}

/// The parts of a process that never change. Shared between scans, so a scan doesn't copy any text.
#[derive(Debug, Default)]
pub struct Exe {
    /// File name, for example "chrome.exe".
    pub name: String,
    pub lower: String,
    pub path: Option<String>,
    pub path_lower: Option<String>,
}

impl Exe {
    pub fn new(name: &str, path: Option<String>) -> Arc<Exe> {
        Arc::new(Exe { name: name.to_string(), lower: name.to_lowercase(), path_lower: path.as_ref().map(|p| p.to_lowercase()), path })
    }
}

/// A process ID plus its start time. Windows reuses IDs, so the pair is what identifies a process.
pub type Key = (u32, i64);

/// One running process at one moment.
#[derive(Clone, Debug)]
pub struct Proc {
    pub pid: u32,
    pub parent: u32,
    pub exe: Arc<Exe>,
    pub session: u32,
    /// Start time as a UTC FILETIME. 0 when unknown.
    pub start: i64,
    /// False when PureFrame couldn't open the process at all.
    pub accessible: bool,
    pub window: bool,
    pub ram: u64,
    pub cpu: f64,
    pub gpu: f64,
    pub vram: u64,
}

impl Proc {
    pub fn key(&self) -> Key {
        (self.pid, self.start)
    }
    pub fn name(&self) -> &str {
        &self.exe.name
    }
    pub fn lower(&self) -> &str {
        &self.exe.lower
    }
    pub fn path_lower(&self) -> Option<&str> {
        self.exe.path_lower.as_deref()
    }
}

/// Facts about the moment a plan is built.
#[derive(Clone, Default)]
pub struct Context {
    pub session: u32,
    pub own_pid: u32,
    pub games: HashSet<u32>,
}

/// The window in front, and whether it covers its whole monitor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Foreground {
    pub pid: u32,
    pub fullscreen: bool,
}

/// "512 MB", "1.5 GB".
pub fn bytes(b: u64) -> String {
    if b == 0 {
        return "0 MB".into();
    }
    let mb = b as f64 / (1024.0 * 1024.0);
    if mb < 1.0 {
        "<1 MB".into()
    } else if mb < 10.0 {
        format!("{mb:.1} MB")
    } else if mb < 1023.5 {
        format!("{mb:.0} MB")
    } else {
        format!("{:.1} GB", mb / 1024.0)
    }
}

/// The size of a memory stick or card, without a needless ".0": "16 GB", "13.9 GB".
pub fn size(b: u64) -> String {
    bytes(b).replace(".0 GB", " GB")
}

/// The RAM Windows can't use, if it's enough to wonder where it went. Every PC loses a few MB to the hardware;
/// built-in graphics can take gigabytes.
pub fn reserved_ram(installed: u64, usable: u64) -> Option<u64> {
    Some(installed.saturating_sub(usable)).filter(|r| *r >= 512 << 20)
}

pub fn percent(v: f64) -> String {
    if v < 0.05 {
        "0%".into()
    } else if v < 9.95 {
        format!("{v:.1}%")
    } else {
        format!("{v:.0}%")
    }
}

pub fn duration(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 { format!("{h}h {m:02}m") } else { format!("{m}m {s:02}s") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_well() {
        assert_eq!(bytes(0), "0 MB");
        assert_eq!(bytes(512 << 20), "512 MB");
        assert_eq!(bytes(3 << 29), "1.5 GB");
        assert_eq!(bytes((1 << 30) - 1), "1.0 GB");
        assert_eq!((size(16 << 30).as_str(), size(3 << 29).as_str()), ("16 GB", "1.5 GB"));
        assert_eq!(reserved_ram(16 << 30, 13 << 30), Some(3 << 30));
        assert_eq!(reserved_ram(16 << 30, (16 << 30) - (120 << 20)), None);
        assert_eq!(percent(0.01), "0%");
        assert_eq!(percent(9.97), "10%");
        assert_eq!(duration(3725), "1h 02m");
        assert_eq!(duration(65), "1m 05s");
    }
}
