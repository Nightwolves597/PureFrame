//! Spots running games. Signals, strongest first:
//!  1. the exe is on your games list (instant);
//!  2. it's installed in a game store library (Steam, Epic, GOG, Xbox, Riot, EA, Ubisoft...);
//!  3. Windows itself has recorded it as a game (Game Bar's game list);
//!  4. a game launcher started it and it has a window, or it's an emulator busy on the GPU;
//!  5. it's fullscreen in front and busy on the GPU (waits twice as long before deciding).
//!
//! Signals 2 to 5 must hold for a few seconds so short-lived launch screens don't trigger a boost.

use super::plan::Tree;
use super::{known, Category, Classifier, Config, Context, Foreground, Key};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

#[derive(Clone, Debug, PartialEq)]
pub struct Game {
    pub key: Key,
    pub name: String,
    pub reason: String,
}

#[derive(Default)]
pub struct Detector {
    first_seen: HashMap<Key, Instant>,
}

impl Detector {
    /// True while something looks like a game but hasn't for long enough yet.
    pub fn is_deciding(&self) -> bool {
        !self.first_seen.is_empty()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn evaluate(
        &mut self,
        cl: &Classifier,
        t: &Tree,
        ctx: &Context,
        fg: Option<Foreground>,
        windows_games: &HashSet<String>,
        ignored: &HashSet<Key>,
        now: Instant,
    ) -> Vec<Game> {
        let cfg = &cl.cfg;
        let plain = Context { session: ctx.session, own_pid: ctx.own_pid, games: HashSet::new() };
        let mut found = vec![];
        let mut candidates: HashMap<Key, Instant> = HashMap::new();

        for (i, p) in t.procs.iter().enumerate() {
            if p.session != ctx.session || p.pid == ctx.own_pid || ignored.contains(&p.key()) {
                continue;
            }
            let mut hit = |reason: &str| found.push(Game { key: p.key(), name: p.name().to_string(), reason: reason.to_string() });
            if !(cfg.games.is_empty() && cfg.never_games.is_empty()) {
                let listed = Config::exe_name(p.lower());
                if cfg.never_games.contains(&listed) {
                    continue;
                }
                if cfg.games.contains(&listed) {
                    hit("on your games list");
                    continue;
                }
            }
            // Nothing below can match a program with no window that isn't using the graphics card.
            if !cfg.auto_detect_games || !(p.window || p.gpu >= 1.0) {
                continue;
            }
            if known::is_never_game(p.lower()) || known::looks_like_helper(p.lower()) {
                continue;
            }
            // Script runtimes count only via a library folder or a launcher (Minecraft is javaw.exe).
            let category = cl.classify(p, &plain).0;
            let runtime = category == Category::Runtime;
            if !runtime && !matches!(category, Category::App | Category::Background) {
                continue;
            }

            let mut delay = cfg.detection_delay_seconds as f64;
            let launcher = || {
                let l = &t.procs[t.parent(i)?];
                known::is_launcher(l.lower(), l.path_lower()).then(|| l.name())
            };
            let reason = if cfg.use_library_folders && known::is_in_game_library(p.path_lower()) {
                "installed in a game library".to_string()
            } else if !runtime && cfg.use_windows_game_list && p.path_lower().is_some_and(|x| windows_games.contains(x)) {
                "Windows knows it's a game".to_string()
            } else if p.window && p.gpu >= 5.0 && known::is_emulator(p.lower()) {
                "emulator running a game".to_string()
            } else if let (true, true, Some(l)) = (p.window, cfg.use_launcher_children, launcher()) {
                format!("started by {l}")
            } else if !runtime
                && cfg.use_fullscreen_heuristic
                && fg.is_some_and(|f| f.pid == p.pid && f.fullscreen)
                && p.gpu >= cfg.fullscreen_gpu_threshold as f64
            {
                delay *= 2.0;
                "fullscreen and using the GPU".to_string()
            } else {
                continue;
            };

            let first = self.first_seen.get(&p.key()).copied().unwrap_or(now);
            candidates.insert(p.key(), first);
            if now.duration_since(first).as_secs_f64() >= delay {
                hit(&reason);
            }
        }
        self.first_seen = candidates;
        found
    }
}

#[cfg(test)]
mod tests {
    use super::super::config::List;
    use super::super::testing::FakeSystem;
    use super::*;
    use std::time::Duration;

    struct Run {
        d: Detector,
        cl: Classifier,
        t0: Instant,
        fg: Option<Foreground>,
        windows: HashSet<String>,
        ignored: HashSet<Key>,
    }
    impl Run {
        fn new(cfg: Config) -> Self {
            Run { d: Detector::default(), cl: Classifier::new(&cfg), t0: Instant::now(), fg: None, windows: HashSet::new(), ignored: HashSet::new() }
        }
        fn at(&mut self, s: &FakeSystem, secs: u64) -> Vec<Game> {
            let t = Tree::new(&s.procs);
            let now = self.t0 + Duration::from_secs(secs);
            self.d.evaluate(&self.cl, &t, &FakeSystem::ctx(5000, &[]), self.fg, &self.windows, &self.ignored, now)
        }
        fn pids(&mut self, s: &FakeSystem, secs: u64) -> Vec<u32> {
            self.at(s, secs).iter().map(|g| g.key.0).collect()
        }
    }
    const NONE: [u32; 0] = [];

    #[test]
    fn steam_game_is_detected_after_the_delay() {
        let mut s = FakeSystem::new();
        s.add(3000, 1000, "steam.exe").window = true;
        s.add_at(3100, 3000, "eldenring.exe", r"D:\SteamLibrary\steamapps\common\ELDEN RING\Game\eldenring.exe").window = true;
        let mut r = Run::new(Config::default());
        assert_eq!(r.pids(&s, 0), NONE);
        assert!(r.d.is_deciding());
        assert_eq!(r.pids(&s, 2), NONE);
        assert_eq!(r.pids(&s, 4), [3100]);
    }

    #[test]
    fn games_list_is_instant() {
        let mut s = FakeSystem::new();
        s.add(3100, 1000, "mygame.exe");
        let mut c = Config::default();
        c.add("MyGame", List::Games);
        let g = Run::new(c).at(&s, 0);
        assert_eq!((g[0].key.0, g[0].reason.as_str()), (3100, "on your games list"));
    }

    #[test]
    fn crash_handlers_installers_and_launchers_in_game_folders_are_not_games() {
        let mut s = FakeSystem::new();
        let dir = r"C:\Program Files (x86)\Steam\steamapps\common\SomeGame\";
        for (i, n) in ["UnityCrashHandler64.exe", "vc_redist.x64.exe", "EasyAntiCheat_EOS_Setup.exe"].iter().enumerate() {
            s.add_at(3100 + i as u32, 1000, n, &format!("{dir}{n}")).window = true;
        }
        s.add_at(3103, 1000, "steam.exe", r"C:\Program Files (x86)\Steam\steam.exe").window = true;
        let mut r = Run::new(Config::default());
        r.at(&s, 0);
        assert_eq!(r.pids(&s, 30), NONE);
    }

    #[test]
    fn child_of_a_launcher_with_a_window_is_a_game() {
        let mut s = FakeSystem::new();
        s.add(3000, 1000, "Battle.net.exe").window = true;
        s.add_at(3100, 3000, "Overwatch.exe", r"C:\Program Files (x86)\Overwatch\_retail_\Overwatch.exe").window = true;
        let mut r = Run::new(Config::default());
        r.at(&s, 0);
        let g = r.at(&s, 5);
        assert_eq!((g.len(), g[0].reason.as_str()), (1, "started by Battle.net.exe"));
    }

    #[test]
    fn fullscreen_gpu_heavy_app_is_detected_but_needs_longer() {
        let mut s = FakeSystem::new();
        let p = s.add_at(3100, 1000, "indiegame.exe", r"C:\Users\me\Downloads\indiegame\indiegame.exe");
        (p.window, p.gpu) = (true, 60.0);
        let mut r = Run::new(Config::default());
        r.fg = Some(Foreground { pid: 3100, fullscreen: true });
        r.at(&s, 0);
        assert_eq!(r.pids(&s, 5), NONE);
        assert_eq!(r.pids(&s, 8), [3100]);
    }

    #[test]
    fn fullscreen_browser_video_is_not_a_game() {
        let mut s = FakeSystem::new();
        for (pid, n) in [(4000, "chrome.exe"), (4100, "vlc.exe")] {
            let p = s.add(pid, 1000, n);
            (p.window, p.gpu) = (true, 40.0);
        }
        for pid in [4000, 4100] {
            let mut r = Run::new(Config::default());
            r.fg = Some(Foreground { pid, fullscreen: true });
            r.at(&s, 0);
            assert_eq!(r.pids(&s, 60), NONE);
        }
    }

    #[test]
    fn windows_game_list_is_used() {
        let mut s = FakeSystem::new();
        let path = r"C:\Program Files (x86)\Overwatch\_retail_\Overwatch.exe";
        s.add_at(3100, 1000, "Overwatch.exe", path).window = true;
        let mut r = Run::new(Config::default());
        r.windows.insert(path.to_lowercase());
        r.at(&s, 0);
        assert_eq!(r.pids(&s, 4), [3100]);
    }

    #[test]
    fn never_games_list_and_ignored_games_win() {
        let mut s = FakeSystem::new();
        let key = {
            let p = s.add_at(3100, 1000, "mygame.exe", r"C:\Games\mygame.exe");
            p.window = true;
            p.key()
        };
        let mut c = Config::default();
        c.add("mygame.exe", List::NeverGames);
        let mut r = Run::new(c);
        r.at(&s, 0);
        assert_eq!(r.pids(&s, 3600), NONE);

        let mut r = Run::new(Config::default());
        r.ignored.insert(key);
        r.at(&s, 0);
        assert_eq!(r.pids(&s, 30), NONE);
    }

    #[test]
    fn auto_detect_off_still_honors_the_games_list() {
        let mut s = FakeSystem::new();
        s.add_at(3100, 1000, "eldenring.exe", r"D:\SteamLibrary\steamapps\common\ELDEN RING\eldenring.exe").window = true;
        s.add(3200, 1000, "mygame.exe").window = true;
        let mut c = Config { auto_detect_games: false, ..Default::default() };
        c.add("mygame.exe", List::Games);
        let mut r = Run::new(c);
        r.at(&s, 0);
        assert_eq!(r.pids(&s, 30), [3200]);
    }

    #[test]
    fn minecraft_started_by_its_launcher_is_a_game_but_a_random_java_app_is_not() {
        let mut s = FakeSystem::new();
        s.add(3000, 1000, "MinecraftLauncher.exe").window = true;
        s.add(3100, 3000, "javaw.exe").window = true;
        let p = s.add_at(3200, 1000, "javaw.exe", r"C:\Tools\someide\javaw.exe");
        (p.window, p.gpu) = (true, 50.0);
        let mut r = Run::new(Config::default());
        r.fg = Some(Foreground { pid: 3200, fullscreen: true });
        r.at(&s, 0);
        assert_eq!(r.pids(&s, 30), [3100]);
    }

    #[test]
    fn wallpaper_engine_from_steam_is_not_a_game() {
        let mut s = FakeSystem::new();
        let p = s.add_at(3100, 1000, "wallpaper64.exe", r"C:\Program Files (x86)\Steam\steamapps\common\wallpaper_engine\wallpaper64.exe");
        (p.window, p.gpu) = (true, 20.0);
        let mut r = Run::new(Config::default());
        r.at(&s, 0);
        assert_eq!(r.pids(&s, 30), NONE);
    }

    #[test]
    fn emulator_running_a_game_is_detected() {
        let mut s = FakeSystem::new();
        for (pid, n, gpu) in [(3100, "pcsx2-qt.exe", 30.0), (3200, "retroarch.exe", 1.0)] {
            let p = s.add_at(pid, 1000, n, &format!(r"C:\Emu\{n}"));
            (p.window, p.gpu) = (true, gpu);
        }
        let mut r = Run::new(Config::default());
        r.at(&s, 0);
        assert_eq!(r.pids(&s, 5), [3100]);
    }
}
