//! Turns a process list into a plan: what to keep, close or pause.
//! Works on the process tree so that:
//!  - everything a game, launcher, overlay or driver helper started is kept with it;
//!  - PureFrame and whatever started it are kept;
//!  - processes are handled as groups (chrome.exe and all its chrome.exe children are one app).

use super::classify::passes_keep_to_children;
use super::{known, Action, Category, Classifier, Context, Proc};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

const MAX_DEPTH: usize = 64;

/// Finds processes by ID. Holds positions in the process list it was made from.
pub struct Tree<'a> {
    pub procs: &'a [Proc],
    by_pid: HashMap<u32, usize>,
}

impl<'a> Tree<'a> {
    pub fn new(procs: &'a [Proc]) -> Self {
        Tree { procs, by_pid: procs.iter().enumerate().map(|(i, p)| (p.pid, i)).collect() }
    }

    pub fn find(&self, pid: u32) -> Option<usize> {
        self.by_pid.get(&pid).copied()
    }

    /// A parent is only trusted if it started before the child. Windows reuses process IDs, so a "parent" that
    /// started later is an unrelated process that got the dead parent's ID.
    pub fn parent(&self, i: usize) -> Option<usize> {
        let c = &self.procs[i];
        if c.parent == 0 || c.parent == c.pid {
            return None;
        }
        let p = self.find(c.parent)?;
        let later = c.start != 0 && self.procs[p].start != 0 && self.procs[p].start > c.start;
        (!later).then_some(p)
    }

    /// Parent, grandparent and so on.
    pub fn ancestors(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        let mut seen = vec![i];
        std::iter::from_fn(move || {
            let next = self.parent(*seen.last()?)?;
            if seen.len() > MAX_DEPTH || seen.contains(&next) {
                return None;
            }
            seen.push(next);
            Some(next)
        })
    }

    /// Everything started by any of these processes, directly or not.
    pub fn descendants(&self, roots: &HashSet<u32>) -> Vec<usize> {
        (0..self.procs.len())
            .filter(|&i| !roots.contains(&self.procs[i].pid) && self.ancestors(i).any(|a| roots.contains(&self.procs[a].pid)))
            .collect()
    }
}

/// The decision for one process.
#[derive(Clone, Debug)]
pub struct Entry {
    pub category: Category,
    pub action: Action,
    pub reason: Cow<'static, str>,
    /// The top process of a group (a process plus its same-named children). Actions apply to whole groups.
    pub is_root: bool,
    root: usize,
    /// This process goes with an ancestor app (a work app's helpers close or pause with it).
    follows: Option<usize>,
    /// Kept, but run in Windows' efficiency mode during the game.
    pub efficiency: bool,
    /// Kept, but its CPU priority is lowered while the game runs.
    pub lower_priority: bool,
    /// For a group's top process: positions of every process in the group, itself first.
    pub group: Vec<usize>,
}

/// One [`Entry`] per process, in the same order as the process list.
pub struct Plan {
    pub entries: Vec<Entry>,
}

impl Plan {
    /// The groups that will be closed or paused.
    pub fn roots(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.entries.len()).filter(|&i| self.entries[i].is_root && self.entries[i].action != Action::Keep)
    }
}

pub fn build(cl: &Classifier, t: &Tree, ctx: &Context) -> Plan {
    let procs = t.procs;
    // 1. Each process on its own.
    let mut e: Vec<Entry> = procs
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let (category, reason) = cl.classify(p, ctx);
            Entry {
                category,
                action: cl.action_for(category, p),
                reason: Cow::Borrowed(reason),
                is_root: false,
                root: i,
                follows: None,
                efficiency: false,
                lower_priority: false,
                group: vec![],
            }
        })
        .collect();
    let base: Vec<Action> = e.iter().map(|x| x.action).collect();

    // 2. Children of kept games / launchers / tools are kept too.
    for i in 0..e.len() {
        if e[i].action == Action::Keep {
            continue;
        }
        for a in t.ancestors(i) {
            let (ac, an) = (e[a].category, procs[a].name());
            if ac == Category::Game {
                e[i].category = Category::Game;
                e[i].action = Action::Keep;
                e[i].reason = format!("Part of the game ({an})").into();
                break;
            }
            // Your own close / pause lists win over "started by a kept app".
            if matches!(e[i].category, Category::UserClose | Category::UserPause) {
                break;
            }
            if passes_keep_to_children(ac, base[a]) {
                e[i].action = Action::Keep;
                e[i].reason = format!("Started by {an}").into();
                break;
            }
            if base[a] == Action::Close && matches!(ac, Category::WorkApp | Category::BrowserNoRestore) {
                // Helpers of an editor that's being closed (build tools, language servers) go with it:
                // closed if it closes, paused if it asks to save and gets paused.
                e[i].action = Action::Close;
                e[i].category = ac;
                e[i].reason = format!("Goes with {an}").into();
                e[i].follows = Some(a);
                break;
            }
            if base[a] == Action::Suspend {
                // Helpers of a paused app pause with it, so the app finds them exactly as it left them.
                e[i].action = Action::Suspend;
                e[i].reason = format!("Paused along with {an}").into();
                break;
            }
        }
    }

    // 3. PureFrame's own parent chain (the terminal or shortcut that started it) is never touched, and neither is
    //    whatever started the game (a terminal, a mod manager, a launcher script).
    for (pid, why) in std::iter::once((ctx.own_pid, None)).chain(ctx.games.iter().map(|g| (*g, Some(())))) {
        let Some(i) = t.find(pid) else { continue };
        for a in t.ancestors(i) {
            if e[a].action != Action::Keep {
                e[a].action = Action::Keep;
                e[a].reason = match why {
                    None => "Started PureFrame".into(),
                    Some(()) => format!("Started the game ({})", procs[i].name()).into(),
                };
            }
        }
    }

    // A launcher that started the game keeps its own helpers (Steam without its web helper just starts it again).
    // Putting one of them on your close list still works.
    for i in 0..e.len() {
        if e[i].action != Action::Keep && e[i].category == Category::Launcher {
            let started_it = |a: usize| e[a].category == Category::Launcher && e[a].action == Action::Keep;
            if let Some(a) = t.ancestors(i).find(|a| started_it(*a)) {
                e[i].reason = format!("Belongs to {}, which started the game", procs[a].name()).into();
                e[i].action = Action::Keep;
            }
        }
    }

    // 4. Group same-named parent/child processes and pick the top of each group.
    for i in 0..e.len() {
        if e[i].action == Action::Keep {
            continue;
        }
        let mut root = i;
        for _ in 0..MAX_DEPTH {
            match t.parent(root) {
                Some(p) if e[p].action != Action::Keep && procs[p].lower() == procs[root].lower() => root = p,
                _ => break,
            }
        }
        e[i].root = root;
    }
    // Helpers that follow an app join that app's group.
    for i in 0..e.len() {
        let Some(owner) = e[i].follows else { continue };
        if e[owner].action == Action::Keep {
            e[i].follows = None;
        } else {
            e[i].root = e[owner].root;
        }
    }
    for i in 0..e.len() {
        if e[i].action == Action::Keep {
            continue;
        }
        let r = e[i].root;
        e[r].is_root = true;
        if i != r {
            e[i].action = e[r].action;
            if e[i].follows.is_none() {
                e[i].category = e[r].category;
                e[i].reason = format!("Part of {}", procs[r].name()).into();
            }
        }
    }
    for i in 0..e.len() {
        if e[i].is_root {
            e[i].group.insert(0, i);
        } else if e[i].action != Action::Keep {
            let r = e[i].root;
            e[r].group.push(i);
        }
    }

    // 5. Launchers stay, but at a lower CPU priority; launchers and control centers in efficiency mode.
    for (x, p) in e.iter_mut().zip(procs) {
        if x.action != Action::Keep {
            continue;
        }
        x.lower_priority = cl.cfg.lower_launcher_priority && x.category == Category::Launcher;
        x.efficiency = cl.cfg.efficiency_mode_for_kept_tools
            && !ctx.games.contains(&p.pid)
            && known::can_run_in_efficiency_mode(x.category, p.lower());
    }
    Plan { entries: e }
}

#[cfg(test)]
mod tests {
    use super::super::config::List;
    use super::super::testing::FakeSystem;
    use super::super::Config;
    use super::*;
    use Action::*;

    struct Built {
        plan: Plan,
        pids: Vec<u32>,
    }
    impl Built {
        fn get(&self, pid: u32) -> &Entry {
            &self.plan.entries[self.pids.iter().position(|p| *p == pid).unwrap()]
        }
        fn act(&self, pid: u32) -> Action {
            self.get(pid).action
        }
        fn group(&self, pid: u32) -> Vec<u32> {
            self.get(pid).group.iter().map(|i| self.pids[*i]).collect()
        }
    }
    fn build_with(s: &FakeSystem, cfg: &Config, own: u32, games: &[u32]) -> Built {
        let plan = build(&Classifier::new(cfg), &Tree::new(&s.procs), &FakeSystem::ctx(own, games));
        Built { plan, pids: s.procs.iter().map(|p| p.pid).collect() }
    }
    fn plan(s: &FakeSystem) -> Built {
        build_with(s, &Config::default(), 5000, &[])
    }
    fn with(s: &FakeSystem, f: impl FnOnce(&mut Config)) -> Built {
        let mut c = Config::default();
        f(&mut c);
        build_with(s, &c, 5000, &[])
    }

    #[test]
    fn windows_and_services_are_never_touched() {
        let mut s = FakeSystem::new();
        s.add(1100, 900, "randomservice.exe").session = 0;
        let p = plan(&s);
        for pid in [4, 700, 900, 1000, 1100] {
            assert_eq!(p.act(pid), Keep);
        }
        assert_eq!(p.get(1100).category, Category::Critical);
    }

    #[test]
    fn your_lists_also_work_for_programs_without_an_exe_extension() {
        let mut s = FakeSystem::new();
        s.add(2000, 1000, "some-agent");
        assert_eq!(with(&s, |c| c.add("some-agent", List::Keep)).act(2000), Keep);
    }

    #[test]
    fn ordinary_apps_and_tray_apps_are_closed() {
        let mut s = FakeSystem::new();
        s.add(2000, 1000, "someapp.exe").window = true;
        s.add(2100, 1000, "onedrive.exe");
        let p = plan(&s);
        assert_eq!((p.act(2000), p.get(2000).category), (Close, Category::App));
        assert_eq!((p.act(2100), p.get(2100).category), (Close, Category::Background));
    }

    #[test]
    fn game_and_everything_it_started_is_kept() {
        let mut s = FakeSystem::new();
        s.add(3000, 1000, "steam.exe").window = true;
        s.add(3100, 3000, "mygame.exe").window = true;
        s.add(3200, 3100, "mygame_helper_thing.exe");
        let p = build_with(&s, &Config::default(), 5000, &[3100]);
        assert_eq!(p.get(3100).category, Category::Game);
        assert_eq!((p.act(3200), p.get(3200).category), (Keep, Category::Game));
        assert_eq!((p.act(3000), p.get(3000).category), (Keep, Category::Launcher));
    }

    #[test]
    fn keep_passes_down_from_launchers_but_not_from_explorer() {
        let mut s = FakeSystem::new();
        s.add(3000, 1000, "battle.net.exe").window = true;
        s.add(3050, 3000, "someblizzardhelper.exe");
        s.add(3060, 1000, "someotherhelper.exe");
        let p = plan(&s);
        assert_eq!((p.act(3050), p.act(3060)), (Keep, Close));
    }

    #[test]
    fn monitoring_security_anti_cheat_and_hardware_are_kept() {
        let mut s = FakeSystem::new();
        let names = [
            "MSIAfterburner.exe", "RTSS.exe", "HWiNFO64.exe", "PresentMon-2.3.0-x64.exe", "vgtray.exe", "EasyAntiCheat_EOS.exe",
            "lghub_agent.exe", "Razer Synapse Service Process.exe", "SecurityHealthSystray.exe", "FanControl.exe",
        ];
        for (i, n) in names.iter().enumerate() {
            s.add(2000 + i as u32, 1000, n);
        }
        let p = plan(&s);
        for i in 0..names.len() as u32 {
            assert_eq!(p.act(2000 + i), Keep, "{}", names[i as usize]);
        }
        assert_eq!(p.get(2003).category, Category::Monitoring);
        assert_eq!(p.get(2005).category, Category::AntiCheat);
    }

    #[test]
    fn chrome_children_form_one_group_with_the_main_process_on_top() {
        let mut s = FakeSystem::new();
        s.add(4000, 1000, "chrome.exe").window = true;
        s.add(4001, 4000, "chrome.exe");
        s.add(4002, 4000, "chrome.exe");
        s.add(4003, 4002, "chrome.exe");
        let p = plan(&s);
        assert!(p.get(4000).is_root && !p.get(4003).is_root);
        assert_eq!(p.get(4000).category, Category::Browser);
        assert_eq!(p.group(4000), [4000, 4001, 4002, 4003]);
        assert_eq!(p.plan.roots().count(), 1);
    }

    #[test]
    fn child_with_a_different_name_is_its_own_group() {
        let mut s = FakeSystem::new();
        s.add(4000, 1000, "someapp.exe").window = true;
        s.add(4001, 4000, "msedgewebview2.exe");
        let p = plan(&s);
        assert!(p.get(4000).is_root && p.get(4001).is_root);
        assert_eq!(p.plan.roots().count(), 2);
    }

    #[test]
    fn work_apps_and_browsers_close_but_runtimes_terminals_and_vms_pause() {
        let mut s = FakeSystem::new();
        for (i, n) in ["WINWORD.EXE", "Code.exe", "firefox.exe", "node.exe", "vmware-vmx.exe", "WindowsTerminal.exe", "7zG.exe"].iter().enumerate() {
            s.add(2000 + i as u32, 1000, n).window = i != 3;
        }
        let p = plan(&s);
        assert!((2000..=2002).all(|i| p.act(i) == Close));
        assert!((2003..=2006).all(|i| p.act(i) == Suspend));
        let p = with(&s, |c| c.close_work_apps = false);
        assert!((2000..=2002).all(|i| p.act(i) == Suspend));
    }

    #[test]
    fn your_close_list_beats_being_started_by_a_launcher() {
        let mut s = FakeSystem::new();
        s.add(2000, 1000, "steam.exe").window = true;
        s.add(2001, 2000, "steamwebhelper.exe");
        let p = with(&s, |c| c.add("steamwebhelper.exe", List::Close));
        assert_eq!((p.act(2000), p.act(2001)), (Keep, Close));
    }

    #[test]
    fn launchers_and_tools_close_if_you_say_so_but_never_the_one_that_started_the_game() {
        let mut s = FakeSystem::new();
        s.add(2000, 1000, "steam.exe").window = true;
        s.add(2001, 2000, "steamwebhelper.exe");
        s.add(2002, 2000, "mygame.exe").window = true;
        s.add(2003, 1000, "EpicGamesLauncher.exe").window = true;
        s.add(2004, 1000, "MSIAfterburner.exe");
        s.add(2005, 1000, "Lenovo Legion Toolkit.exe");
        s.add(2006, 1000, "vgtray.exe");
        let all = 2000..=2006;
        assert!(plan(&s).plan.entries.iter().zip(&s.procs).all(|(e, p)| !all.contains(&p.pid) || p.pid == 2002 || e.action == Keep));
        let c = Config { keep_launchers: false, keep_monitoring: false, keep_hardware_tools: false, ..Default::default() };
        let p = build_with(&s, &c, 5000, &[2002]);
        assert_eq!([2000, 2001, 2002].map(|i| p.act(i)), [Keep; 3]);
        assert_eq!([2003, 2004, 2005].map(|i| p.act(i)), [Close; 3]);
        assert_eq!(p.act(2006), Keep); // anti-cheat, always
    }

    #[test]
    fn windows_extras_are_closed_and_windows_core_is_kept() {
        let mut s = FakeSystem::new();
        s.add(2000, 1000, "SearchHost.exe");
        s.add(2001, 1000, "Widgets.exe");
        s.add(2002, 2001, "msedgewebview2.exe");
        for (i, n) in ["dwm.exe", "DefenderSessionHelper.exe", "FnHotkeyCapsLKNumLK.exe", "PanGPA.exe"].iter().enumerate() {
            s.add(2003 + i as u32, 1000, n);
        }
        let p = plan(&s);
        assert_eq!(p.get(2000).category, Category::WindowsExtra);
        assert!((2000..=2002).all(|i| p.act(i) == Close));
        assert!((2003..=2006).all(|i| p.act(i) == Keep));
        assert_eq!(with(&s, |c| c.close_windows_extras = false).act(2000), Keep);
    }

    #[test]
    fn stripping_windows_ends_what_waits_in_ram_but_never_the_core() {
        let mut s = FakeSystem::new();
        s.add(1100, 900, "StartMenuExperienceHost.exe");
        s.add(1200, 900, "sihost.exe");
        s.add(1300, 700, "dwm.exe");
        let p = plan(&s);
        assert_eq!([1100, 1200, 1300, 1000].map(|i| p.act(i)), [Close, Keep, Keep, Keep]);
        assert_eq!(with(&s, |c| c.strip_windows = false).act(1100), Keep);
    }

    #[test]
    fn pureframe_and_the_terminal_that_started_it_are_kept() {
        let mut s = FakeSystem::new();
        s.add(4500, 1000, "WindowsTerminal.exe").window = true;
        s.add(4600, 4500, "pwsh.exe");
        s.add(5000, 4600, "PureFrame-2.0.0-win-x64.exe").window = true;
        let p = plan(&s);
        assert!([5000, 4600, 4500].iter().all(|i| p.act(*i) == Keep));
    }

    #[test]
    fn a_parent_that_started_after_the_child_is_not_trusted() {
        // pid 3000 is a new process that reused the ID of the child's dead parent.
        let mut s = FakeSystem::new();
        s.add(3100, 3000, "orphan.exe").start = 100;
        s.add(3000, 1000, "steam.exe").start = 99_999;
        assert_eq!(plan(&s).act(3100), Close);
    }

    #[test]
    fn voice_chat_media_and_streaming_follow_the_settings() {
        let mut s = FakeSystem::new();
        for (i, n) in ["Discord.exe", "Spotify.exe", "obs64.exe"].iter().enumerate() {
            s.add(2000 + i as u32, 1000, n).window = true;
        }
        let p = plan(&s);
        assert_eq!((p.act(2000), p.act(2001), p.act(2002)), (Close, Close, Keep));
        let p = with(&s, |c| (c.keep_voice_chat, c.keep_media_players) = (true, true));
        assert_eq!((p.act(2000), p.act(2001)), (Keep, Keep));
    }

    #[test]
    fn your_lists_override_built_in_rules_but_not_safety_rules() {
        let mut s = FakeSystem::new();
        s.add(2000, 1000, "discord.exe").window = true;
        s.add(2001, 1000, "notepad.exe").window = true;
        s.add(2002, 1000, "vgtray.exe");
        let p = with(&s, |c| {
            c.add("Discord", List::Keep);
            c.add("notepad", List::Close);
            c.add("vgtray.exe", List::Close);
        });
        assert_eq!((p.act(2000), p.act(2001), p.act(2002)), (Keep, Close, Keep));
    }

    #[test]
    fn pause_mode_pauses_instead_of_closing() {
        let mut s = FakeSystem::new();
        s.add(2000, 1000, "someapp.exe").window = true;
        s.add(2001, 1000, "traything.exe");
        let p = with(&s, |c| (c.windowed_apps, c.background_apps) = (Suspend, Suspend));
        assert_eq!((p.act(2000), p.act(2001)), (Suspend, Suspend));
    }

    #[test]
    fn processes_it_cannot_open_are_left_alone() {
        let mut s = FakeSystem::new();
        s.add(2000, 1000, "elevatedthing.exe").accessible = false;
        let p = plan(&s);
        assert_eq!((p.act(2000), p.get(2000).category), (Keep, Category::NoAccess));
    }

    #[test]
    fn whatever_started_the_game_is_kept() {
        let mut s = FakeSystem::new();
        s.add(4500, 1000, "WindowsTerminal.exe").window = true;
        s.add(4600, 4500, "pwsh.exe");
        s.add(4700, 4600, "javaw.exe").window = true;
        s.add(4800, 1000, "WindowsTerminal.exe").window = true;
        let p = build_with(&s, &Config::default(), 5000, &[4700]);
        assert_eq!((p.act(4500), p.act(4600), p.act(4800)), (Keep, Keep, Suspend));
        assert!(p.get(4600).reason.starts_with("Started the game"));
    }

    #[test]
    fn screenshot_and_frame_generation_tools_are_kept() {
        let mut s = FakeSystem::new();
        for (i, n) in ["ShareX.exe", "LosslessScaling.exe", "flux.exe", "EarTrumpet.exe"].iter().enumerate() {
            s.add(2000 + i as u32, 1000, n);
        }
        let p = plan(&s);
        assert!((2000..=2003).all(|i| p.act(i) == Keep));
    }

    #[test]
    fn helpers_of_a_work_app_pause_or_close_with_it() {
        let mut s = FakeSystem::new();
        s.add(2000, 1000, "devenv.exe").window = true;
        s.add(2001, 2000, "ServiceHub.Host.dotnet.x64.exe");
        s.add(2002, 2000, "MSBuild.exe");
        let p = with(&s, |c| c.close_work_apps = false);
        assert_eq!((p.act(2001), p.act(2002)), (Suspend, Suspend));
        let p = plan(&s);
        assert!(p.get(2000).is_root);
        assert_eq!((p.act(2000), p.group(2000)), (Close, vec![2000, 2001, 2002]));
        assert_eq!(p.plan.roots().count(), 1);
    }

    #[test]
    fn installers_and_updaters_are_paused_not_ended() {
        let mut s = FakeSystem::new();
        s.add(2000, 1000, "SomeAppSetup.exe");
        s.add(2001, 1000, "OneDriveStandaloneUpdater.exe");
        let p = plan(&s);
        assert_eq!((p.act(2000), p.act(2001)), (Suspend, Suspend));
    }

    #[test]
    fn launchers_and_control_centers_get_efficiency_mode_but_audio_and_input_tools_do_not() {
        let mut s = FakeSystem::new();
        s.add(2000, 1000, "steam.exe").window = true;
        s.add(2001, 1000, "Lenovo Legion Toolkit.exe");
        s.add(2002, 1000, "voicemeeter8x64.exe");
        s.add(2003, 1000, "lghub_agent.exe");
        s.add(2004, 2000, "gameoverlayui64.exe");
        let p = plan(&s);
        assert_eq!([2000, 2001, 2002, 2003, 2004].map(|i| p.get(i).efficiency), [true, true, false, false, false]);
        assert!(p.get(2000).lower_priority && !p.get(2001).lower_priority);
        assert!(!with(&s, |c| c.efficiency_mode_for_kept_tools = false).get(2000).efficiency);
    }
}
