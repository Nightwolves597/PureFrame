//! The part that does the work. Runs on its own thread: watches for games, closes and pauses programs when one
//! starts, keeps things clear while it runs, and puts everything back when it closes. The window and tray talk to it
//! only through [`Engine::send`], so there's no locking.

use crate::core::config::{Enforce, GamePriority, List, PowerMode};
use crate::core::detect::{Detector, Game};
use crate::core::plan::{build, Plan, Tree};
use crate::core::services::ConnectionWatch;
use crate::core::session::{reopen_order, ClosedApp, PriorityChange, ProcRef, Session};
use crate::core::update::Update;
use crate::core::{bytes, known, Action, Category, Classifier, Config, Context, Foreground, Key, Proc};
use crate::log;
use crate::win::gpu::Gpu;
use crate::win::scan::{self, Scanner, Window};
use crate::win::system::System;
use crate::win::{control, network, now_filetime, taskbar, tweaks, CONFIG_FILE, SESSION_FILE};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Threading::BELOW_NORMAL_PRIORITY_CLASS;

pub enum Command {
    SetConfig(Box<Config>),
    BoostNow,
    Restore,
    /// Don't reopen the apps that are still waiting to come back.
    SkipReopening,
    /// Close every copy of this program right now, game or not.
    CloseNow(String),
    /// The hotkey: restores if a boost is on, otherwise boosts for whatever app is in front.
    Hotkey,
    /// The window opened or closed.
    Visible(bool),
    /// Windows is signing out: resume everything right away, reopen nothing. Answers when done.
    WindowsIsClosing(Sender<()>),
    /// Undo any boost and end the thread. Answers when done.
    Stop(Sender<()>),
}

/// News for the window and tray.
pub enum Event {
    Snapshot(Box<Snapshot>),
    Notify(String, String),
    /// The game's name when a boost starts ("" for one started by hand), None when it ends.
    Boost(Option<String>),
    /// A [`Command::CloseNow`] is done, whether it worked or not.
    CloseDone(String),
    /// How far looking for a new version is. Comes from the updater, not the engine.
    Update(Update),
}

/// All processes with the same exe name, added up.
#[derive(Clone, Debug)]
pub struct Row {
    pub name: String,
    pub count: usize,
    pub path: Option<String>,
    pub category: Category,
    pub action: Action,
    pub reason: Cow<'static, str>,
    pub paused: bool,
    pub cpu: f64,
    pub ram: u64,
    pub vram: u64,
    pub gpu: f64,
    /// What closing (RAM and video memory) or pausing (RAM) its processes would free.
    pub frees_ram: u64,
    pub frees_vram: u64,
}

#[derive(Clone, Debug)]
pub struct Boost {
    pub game: String,
    pub manual: bool,
    pub since: Instant,
    pub closed: u32,
    pub paused: usize,
    pub ram_freed: u64,
    pub vram_freed: u64,
}

/// Everything the window shows, at one moment.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub rows: Vec<Row>,
    pub cpu: f64,
    pub threads: usize,
    /// What Windows can use, and what's in the PC.
    pub ram_total: u64,
    pub ram_installed: u64,
    pub ram_free: u64,
    pub ram_kernel: u64,
    pub gpu_ok: bool,
    pub gpu_name: String,
    pub gpu_load: f64,
    pub vram_total: u64,
    pub vram_used: u64,
    pub boost: Option<Boost>,
    pub returning: Option<Progress>,
}

/// Apps coming back after a game.
#[derive(Clone, Debug)]
pub struct Progress {
    pub opened: usize,
    pub total: usize,
    pub now: String,
}

pub struct Engine {
    tx: Sender<Command>,
}

impl Engine {
    /// `tell` is called on the engine's thread. Games started before `not_before` (a FILETIME) aren't boosted.
    pub fn start(cfg: Config, not_before: Option<i64>, tell: impl Fn(Event) + Send + 'static) -> Engine {
        let (tx, rx) = channel();
        std::thread::Builder::new()
            .name("engine".into())
            .stack_size(512 << 10)
            .spawn(move || Worker::new(cfg, not_before, Box::new(tell)).run(rx))
            .expect("Windows couldn't start a thread");
        Engine { tx }
    }

    pub fn send(&self, c: Command) {
        let _ = self.tx.send(c);
    }

    /// Sends a command that answers, and waits for the answer.
    pub fn send_and_wait(&self, c: impl FnOnce(Sender<()>) -> Command, at_most: Duration) {
        let (tx, rx) = channel();
        self.send(c(tx));
        let _ = rx.recv_timeout(at_most);
    }
}

/// How often it looks while nobody is watching. Nothing has to be instant: a game takes longer than this to load.
const IDLE: Duration = Duration::from_secs(3);
const VISIBLE: Duration = Duration::from_secs(2);
/// With no change in what's running, a full check still happens this often.
const FULL_CHECK: Duration = Duration::from_secs(12);

/// Between two apps coming back: at least this long, then until the PC has calmed down, but never longer than the last.
const REOPEN_SHORTEST: Duration = Duration::from_secs(3);
const REOPEN_LONGEST: Duration = Duration::from_secs(10);
const CALM_CPU: f64 = 35.0;
/// How often it looks while apps are coming back.
const REOPEN_STEP: Duration = Duration::from_millis(400);

/// Your apps that still have to come back after a game. Windows itself is already back by then. Opening everything at
/// once makes the PC crawl, so they go one by one.
struct Returning {
    apps: VecDeque<ClosedApp>,
    total: usize,
    opened: usize,
    resumed: usize,
    /// The app that's opening now, and since when. No name: Windows itself, which gets a moment before the first app.
    now: Option<(String, Instant)>,
    /// Windows already put on the taskbar once. If you open one again, it stays open.
    seen: HashSet<isize>,
    load: System,
}

struct Worker {
    tell: Box<dyn Fn(Event) + Send>,
    cl: Classifier,
    scanner: Scanner,
    sys: System,
    gpu: Gpu,
    windows_games: tweaks::WindowsGames,
    detector: Detector,
    own_pid: u32,
    own_session: u32,

    procs: Vec<Proc>,
    windows: Vec<Window>,
    session: Option<Session>,
    returning: Option<Returning>,
    since: Instant,
    /// When the boost started, as a FILETIME, to compare with process start times.
    since_filetime: i64,
    ignored: HashSet<Key>,
    enforced: HashMap<String, u32>,
    game_gone: Option<Instant>,
    detection_off_until: Option<Instant>,
    leaving_windows: bool,
    /// When services that came back were last stopped again.
    services_checked: Instant,
    connection: ConnectionWatch,
    /// The connection dropped during this game, so services are left alone until the next one.
    hands_off: bool,
    /// The taskbar was closed and isn't back yet.
    taskbar_owed: bool,
    taskbar_tried: Instant,
    /// Set when you opened PureFrame yourself: games that were already running then are left alone.
    not_before: Option<i64>,
    visible: bool,
    reads: u32,
    last_full: Option<Instant>,
    last_front: Option<Foreground>,
}

impl Worker {
    fn new(cfg: Config, not_before: Option<i64>, tell: Box<dyn Fn(Event) + Send>) -> Worker {
        Worker {
            tell,
            cl: Classifier::new(&cfg),
            scanner: Scanner::default(),
            sys: System::default(),
            gpu: Gpu::default(),
            windows_games: Default::default(),
            detector: Detector::default(),
            own_pid: std::process::id(),
            own_session: 0,
            procs: vec![],
            windows: vec![],
            session: None,
            returning: None,
            since: Instant::now(),
            since_filetime: 0,
            ignored: HashSet::new(),
            enforced: HashMap::new(),
            game_gone: None,
            detection_off_until: None,
            leaving_windows: false,
            services_checked: Instant::now(),
            connection: ConnectionWatch::default(),
            hands_off: false,
            taskbar_owed: false,
            taskbar_tried: Instant::now(),
            not_before,
            visible: false,
            reads: 0,
            last_full: None,
            last_front: None,
        }
    }

    fn run(mut self, rx: Receiver<Command>) {
        self.scan(false);
        self.own_session = self.procs.iter().find(|p| p.pid == self.own_pid).map_or(1, |p| p.session);
        self.recover();
        let mut next_look = Instant::now();
        loop {
            if Instant::now() >= next_look {
                self.tick();
                next_look = Instant::now() + if self.visible { VISIBLE } else { IDLE };
            }
            let mut wait = next_look.saturating_duration_since(Instant::now());
            if self.returning.is_some() {
                self.reopen_step();
                wait = wait.min(REOPEN_STEP);
            }
            // Everything sent meanwhile is handled before the next look.
            let mut next = rx.recv_timeout(wait);
            loop {
                match next {
                    Ok(Command::Stop(done)) => {
                        self.end_boost("PureFrame is closing", true);
                        self.reopen_rest_now();
                        let _ = done.send(());
                        return;
                    }
                    Ok(c) => {
                        self.handle(c);
                        next_look = Instant::now();
                    }
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                next = rx.try_recv().map_err(|_| RecvTimeoutError::Timeout);
            }
        }
    }

    fn handle(&mut self, c: Command) {
        self.last_full = None; // something was asked for: look at everything on the next check
        match c {
            Command::SetConfig(cfg) => self.cl = Classifier::new(&cfg),
            Command::BoostNow => self.manual_boost(),
            Command::Restore if self.session.is_some() => self.user_restore(),
            Command::SkipReopening => self.skip_reopening(),
            Command::CloseNow(name) => self.close_now(&name),
            Command::Hotkey if self.session.is_some() => self.user_restore(),
            // The way out if the taskbar is ever missing.
            Command::Hotkey | Command::Restore if !taskbar::is_open() => self.bring_taskbar_back(),
            Command::Restore => {}
            Command::Hotkey => {
                self.scan(true);
                let front = scan::foreground().and_then(|f| self.procs.iter().find(|p| p.pid == f.pid)).cloned();
                match front {
                    Some(p) if matches!(self.cl.classify(&p, &self.context()).0, Category::App | Category::Background) => {
                        let g = Game { key: p.key(), name: p.name().into(), reason: "hotkey pressed in it".into() };
                        self.begin_boost(vec![g]);
                    }
                    _ => self.manual_boost(),
                }
            }
            Command::Visible(v) => {
                self.visible = v;
                if !v {
                    self.gpu.close();
                    self.settle();
                }
            }
            Command::WindowsIsClosing(done) => {
                self.detection_off_until = Some(Instant::now() + Duration::from_secs(60)); // in case it's cancelled
                self.leaving_windows = true;
                self.end_boost("Windows is shutting down", false);
                self.leaving_windows = false;
                self.skip_reopening();
                let _ = done.send(());
            }
            Command::Stop(_) => {}
        }
    }

    // -------------------------------------------------------------- looking

    fn context(&self) -> Context {
        let games = self.session.iter().flat_map(|s| s.games.iter().map(|g| g.pid)).collect();
        Context { session: self.own_session, own_pid: self.own_pid, games }
    }

    /// Reads what's running. Returns whether any process started or ended.
    fn scan(&mut self, with_gpu: bool) -> bool {
        self.windows = scan::windows();
        let shown = self.windows.iter().filter(|w| w.is_app).map(|w| w.pid).collect();
        let mut changed = false;
        self.procs = self.scanner.scan(&shown, &mut changed);
        if with_gpu {
            // Load is the expensive counter, so while only the window needs it, it's read every other time.
            self.reads += 1;
            self.gpu.update(!self.visible || self.reads % 2 == 1);
            for p in &mut self.procs {
                p.gpu = self.gpu.load_by_pid.get(&p.pid).copied().unwrap_or(0.0);
                p.vram = self.gpu.vram_by_pid.get(&p.pid).copied().unwrap_or(0);
            }
        }
        changed
    }

    /// Whether the app in front could turn out to be a game, going by its GPU load.
    fn worth_reading_gpu(&self, front: Option<Foreground>) -> bool {
        let Some(p) = front.and_then(|f| self.procs.iter().find(|p| p.pid == f.pid)) else { return false };
        let unknown = matches!(self.cl.classify(p, &self.context()).0, Category::App | Category::Background);
        let c = &self.cl.cfg;
        c.auto_detect_games
            && unknown
            && !known::is_never_game(p.lower())
            && (known::is_emulator(p.lower()) || (c.use_fullscreen_heuristic && front.is_some_and(|f| f.fullscreen)))
    }

    fn tick(&mut self) {
        let now = Instant::now();
        if self.taskbar_owed && self.session.is_none() && self.taskbar_tried.elapsed() > Duration::from_secs(10) {
            self.bring_taskbar_back();
        }
        let front = scan::foreground();
        let check_gpu = self.session.is_none() && self.worth_reading_gpu(front);
        let gpu = self.visible || check_gpu;
        if !gpu && self.gpu.is_open() {
            self.gpu.close();
        }
        if self.visible {
            self.sys.update();
        }
        let changed = self.scan(gpu);

        // Most of the time nothing happened since the last look, and then there's nothing to decide.
        let due = self.last_full.is_none_or(|t| now - t > FULL_CHECK);
        let waiting = self.detector.is_deciding() || self.game_gone.is_some();
        if !(changed || due || waiting || gpu || front != self.last_front) {
            return;
        }
        self.last_front = front;
        // New programs get a second look a few seconds later, once their window is up.
        self.last_full = Some(if changed { now - FULL_CHECK + IDLE / 2 } else { now });

        if !self.ignored.is_empty() {
            let alive: HashSet<Key> = self.procs.iter().map(|p| p.key()).collect();
            self.ignored.retain(|g| alive.contains(g));
        }
        if self.session.is_some() {
            self.track_games(front, now);
            self.enforce();
            self.watch_connection();
            self.stop_services_again();
        } else if self.cl.cfg.auto_boost && self.detection_off_until.is_none_or(|t| now > t) {
            let mut found = self.detect(front, now);
            if let Some(opened) = self.not_before {
                found.retain(|g| {
                    let new = g.key.1 >= opened;
                    if !new {
                        log!("{} was already running when you opened PureFrame, so it's left alone. Press Boost now to boost it.", g.name);
                        self.ignored.insert(g.key);
                    }
                    new
                });
            }
            if !found.is_empty() {
                self.begin_boost(found);
            }
        }
        self.publish();
    }

    fn detect(&mut self, front: Option<Foreground>, now: Instant) -> Vec<Game> {
        let ctx = self.context();
        self.detector.evaluate(&self.cl, &Tree::new(&self.procs), &ctx, front, self.windows_games.get(), &self.ignored, now)
    }

    // -------------------------------------------------------------- starting a boost

    fn manual_boost(&mut self) {
        if self.session.is_none() {
            self.begin_boost(vec![]);
        }
    }

    fn begin_boost(&mut self, games: Vec<Game>) {
        if self.session.is_some() {
            return;
        }
        self.scan(true); // per-app video memory, for the totals
        let mut memory = System::default();
        memory.update();
        let used_before = memory.ram_total - memory.ram_free;
        self.services_checked = Instant::now();
        self.connection = ConnectionWatch::new(network::connected());
        self.hands_off = false;
        let manual = games.is_empty();
        let name = games.first().map_or("Manual boost".to_string(), |g| g.name.clone());
        self.session = Some(Session {
            game_name: name.clone(),
            reason: games.first().map_or("started by hand".into(), |g| g.reason.clone()),
            manual,
            games: games.iter().map(|g| ProcRef { pid: g.key.0, start_time: g.key.1, name: g.name.clone() }).collect(),
            ..Default::default()
        });
        // Another game while apps were still coming back: the rest waits until this one closes.
        if let Some(r) = self.returning.take() {
            self.with(|s| {
                s.closed = r.apps.into();
            });
        }
        self.since = Instant::now();
        self.since_filetime = now_filetime();
        self.game_gone = None;
        self.enforced.clear();
        self.save();
        if manual {
            log!("Boost started by hand. Press Restore (or the hotkey) when you're done.");
        } else {
            log!("Game detected: {name} ({}). Boosting...", games[0].reason);
        }
        (self.tell)(Event::Boost(Some(if manual { String::new() } else { name.clone() })));

        self.calm_windows();
        let plan = build(&self.cl, &Tree::new(&self.procs), &self.context());
        let roots: Vec<usize> = plan.roots().collect();
        let (closed, paused) = self.execute(&plan, &roots, true);
        self.with(|s| s.closed_total += closed);
        self.adjust_kept(&plan);
        self.system_tweaks();
        self.save();

        let s = self.session.as_ref().unwrap();
        let vram = if self.gpu.available() { format!(" and {} video memory", bytes(s.vram_freed)) } else { String::new() };
        let msg = format!("Closed {} and paused {paused}. Freed about {} RAM{vram}.", count(closed as usize, "app"), bytes(s.ram_freed));
        log!("{msg}");
        memory.update();
        log!("RAM in use on the whole PC, with your game: {} -> {}", bytes(used_before), bytes(memory.ram_total - memory.ram_free));
        if self.cl.cfg.show_notifications {
            let title = if manual { "Boost is on".into() } else { format!("Boosting {name}") };
            (self.tell)(Event::Notify(title, msg));
        }
        if !self.visible {
            self.gpu.close();
        }
        self.settle();
    }

    /// Changes the session, if there is one.
    fn with<R>(&mut self, f: impl FnOnce(&mut Session) -> R) -> Option<R> {
        self.session.as_mut().map(f)
    }

    /// Closes or pauses groups. Returns how many apps were closed and paused.
    fn execute(&mut self, plan: &Plan, roots: &[usize], reopen_later: bool) -> (u32, u32) {
        struct Waiting {
            root: usize,
            members: Vec<Proc>,
            info: ClosedApp,
            ram: u64,
            vram: u64,
        }
        let cfg = self.cl.cfg.clone();
        let (mut closed, mut paused) = (0, 0);
        let mut waiting: Vec<Waiting> = vec![];

        for &root in roots {
            let e = &plan.entries[root];
            let members: Vec<Proc> = e.group.iter().map(|i| self.procs[*i].clone()).collect();
            let top = &members[0];
            let (ram, vram) = (members.iter().map(|m| m.ram).sum(), members.iter().map(|m| m.vram).sum());
            let label = label(&members);
            if !control::can_control(top.key()) {
                if control::is_alive(top.key()) {
                    log!("Skipped {}: no permission. It probably runs as admin; restart PureFrame as admin to manage it.", top.name());
                }
                continue;
            }
            if e.action == Action::Suspend {
                if self.suspend(&members) {
                    paused += 1;
                    if cfg.trim_paused_apps_memory {
                        self.with(|s| s.ram_freed += ram);
                    }
                    log!("Paused {label}");
                }
                continue;
            }

            let had_window = members.iter().any(|m| m.window);
            let info = ClosedApp {
                name: top.name().into(),
                path: top.exe.path.clone(),
                command_line: control::command_line(top.pid),
                app_user_model_id: control::store_app_id(top.pid),
                had_window,
                restore_browser_session: e.category == Category::Browser && had_window,
            };
            let windows: Vec<Window> = self.windows.iter().filter(|w| w.is_app && members.iter().any(|m| m.pid == w.pid)).copied().collect();
            let w = Waiting { root, members, info, ram, vram };
            if !windows.is_empty() {
                // Ask nicely first, exactly like clicking the X.
                control::ask_to_close(&windows);
                waiting.push(w);
            } else if end_all(&w.members) {
                closed += 1;
                self.count_closed(w.info, ram, vram, reopen_later);
                log!("Closed {label}");
            }
        }

        let deadline = Instant::now() + Duration::from_secs(cfg.close_timeout_seconds as u64);
        while Instant::now() < deadline && waiting.iter().any(|w| control::is_alive(w.members[0].key())) {
            std::thread::sleep(Duration::from_millis(200));
        }
        let open_now = if waiting.is_empty() { vec![] } else { scan::windows() };
        for w in waiting {
            let label = label(&w.members);
            let mine: Vec<&Window> = open_now.iter().filter(|x| w.members.iter().any(|m| m.pid == x.pid)).collect();
            let asking = mine.iter().any(|x| x.is_dialog || (x.is_app && !x.enabled));
            let showing = mine.iter().any(|x| x.is_app);
            let gone = !control::is_alive(w.members[0].key());
            let force = !showing || cfg.force_close_stubborn_apps || plan.entries[w.root].category == Category::UserClose;
            if gone || (!asking && force) {
                // Closed by itself (this ends any leftover helpers), or it hid in the tray instead of closing.
                if end_all(&w.members) || gone {
                    closed += 1;
                    self.count_closed(w.info, w.ram, w.vram, reopen_later);
                    log!("Closed {label}{}", if gone { "" } else if showing { " (forced)" } else { " (it was hiding in the tray)" });
                }
                continue;
            }
            // Asking something, probably "Save changes?", is never forced closed.
            let why = if asking { "is asking a question (unsaved work?)" } else { "didn't close" };
            if self.suspend(&w.members) {
                paused += 1;
                log!("{label} {why}, so it was paused instead");
            } else {
                log!("{label} {why}, so it was left alone");
            }
        }
        (closed, paused)
    }

    /// You pressed the X next to a program. It's asked to close like any window, and only ended if it has nothing to
    /// ask you. It isn't reopened later: you closed it, not PureFrame.
    fn close_now(&mut self, name: &str) {
        self.scan(false);
        let ctx = self.context();
        let members: Vec<Proc> = self.procs.iter().filter(|p| p.session == self.own_session && p.name().eq_ignore_ascii_case(name)).cloned().collect();
        let locked = members.iter().any(|p| self.cl.classify(p, &ctx).0.is_locked());
        let outcome = if members.is_empty() || locked { None } else { self.close_politely(&members) };
        if let Some(problem) = outcome {
            log!("{name} {problem}");
            (self.tell)(Event::Notify(format!("{name} is still open"), format!("It {problem}")));
        } else if !members.is_empty() && !locked {
            log!("Closed {} because you asked", label(&members));
        }
        (self.tell)(Event::CloseDone(name.to_string()));
    }

    /// Returns what went wrong, if anything did.
    fn close_politely(&mut self, members: &[Proc]) -> Option<&'static str> {
        if !members.iter().all(|m| control::can_control(m.key()) || !control::is_alive(m.key())) {
            return Some("runs as admin. Restart PureFrame as admin to close it.");
        }
        // A paused app can't answer, so it wakes up first.
        let paused = self.with(|s| {
            let ours = |r: &ProcRef| members.iter().any(|m| m.key() == r.key());
            let (mine, rest) = std::mem::take(&mut s.suspended).into_iter().partition::<Vec<_>, _>(ours);
            s.suspended = rest;
            mine
        });
        for r in paused.iter().flatten() {
            control::resume(r.key());
        }
        if paused.is_some_and(|p| !p.is_empty()) {
            self.save();
        }
        let ours = |w: &&Window| members.iter().any(|m| m.pid == w.pid);
        let before: Vec<Window> = self.windows.iter().filter(ours).copied().collect();
        let open: Vec<Window> = before.iter().filter(|w| w.is_app).copied().collect();
        if !open.is_empty() {
            control::ask_to_close(&open);
            let deadline = Instant::now() + Duration::from_secs(self.cl.cfg.close_timeout_seconds as u64);
            while Instant::now() < deadline && members.iter().any(|m| control::is_alive(m.key())) {
                std::thread::sleep(Duration::from_millis(200));
                let now = scan::windows();
                let new_dialog = |w: &Window| w.is_dialog && !before.iter().any(|b| b.hwnd == w.hwnd);
                if now.iter().filter(ours).any(|w| new_dialog(w) || (w.is_app && !w.enabled)) {
                    return Some("is asking you something, probably to save. Answer it in its own window.");
                }
            }
        }
        for m in members {
            control::terminate(m.key());
        }
        std::thread::sleep(Duration::from_millis(100));
        members.iter().any(|m| control::is_alive(m.key())).then_some("didn't close. Windows wouldn't end it.")
    }

    fn count_closed(&mut self, info: ClosedApp, ram: u64, vram: u64, reopen_later: bool) {
        let name = info.name.to_lowercase();
        let extra = known::is_windows_extra(&name) || known::is_windows_on_demand(&name); // Windows brings these back itself
        self.with(|s| {
            s.ram_freed += ram;
            s.vram_freed += vram;
            if reopen_later && !extra {
                s.closed.push(info);
            }
        });
    }

    fn suspend(&mut self, members: &[Proc]) -> bool {
        let trim = self.cl.cfg.trim_paused_apps_memory;
        let mut any = false;
        for m in members {
            if self.session.as_ref().is_none_or(|s| s.suspended.iter().any(|x| x.key() == m.key())) || !control::suspend(m.key()) {
                continue;
            }
            any = true;
            self.with(|s| s.suspended.push(ProcRef { pid: m.pid, start_time: m.start, name: m.name().into() }));
            if trim {
                control::trim(m.key());
            }
        }
        self.save();
        any
    }

    /// Priorities, efficiency mode and memory of the game and the programs that stay.
    fn adjust_kept(&mut self, plan: &Plan) {
        for g in self.session.as_ref().map(|s| s.games.clone()).unwrap_or_default() {
            self.raise_priority(g.key(), &g.name);
        }
        let mut light = vec![];
        for (p, e) in self.procs.clone().iter().zip(&plan.entries) {
            if e.lower_priority {
                self.change_priority(p.key(), p.name(), BELOW_NORMAL_PRIORITY_CLASS);
            }
            if e.efficiency && control::set_efficiency(p.key(), true) {
                light.push(ProcRef { pid: p.pid, start_time: p.start, name: p.name().into() });
                if self.cl.cfg.trim_kept_tools_memory {
                    control::trim(p.key());
                }
            }
        }
        let n = light.iter().map(|l| l.name.to_lowercase()).collect::<HashSet<_>>().len();
        self.with(|s| s.efficiency.extend(light));
        if n > 0 {
            log!("Efficiency mode on for {} (launchers, control centers)", count(n, "kept tool"));
        }
    }

    fn raise_priority(&mut self, k: Key, name: &str) {
        if self.cl.cfg.game_priority != GamePriority::Normal {
            self.change_priority(k, name, control::priority_class(self.cl.cfg.game_priority));
        }
    }

    fn change_priority(&mut self, k: Key, name: &str, class: u32) {
        let Some(old) = control::priority(k).filter(|o| *o != class) else { return };
        if control::set_priority(k, class) {
            let c = PriorityChange { pid: k.0, start_time: k.1, name: name.into(), original_priority_class: old };
            self.with(|s| s.priorities.push(c));
        }
    }

    /// Transparency and animations. Done before anything is paused: Windows tells every open window about the change,
    /// and a paused window can't answer.
    fn calm_windows(&mut self) {
        if !self.cl.cfg.turn_off_visual_effects {
            return;
        }
        let t = tweaks::transparency_off();
        self.with(|s| s.original_transparency = t);
        self.save();
        let a = tweaks::animations_off().then_some(true);
        self.with(|s| s.original_animations = a);
        self.save();
        if t.is_some() || a.is_some() {
            log!("Transparency and window animations off for the game");
        }
    }

    fn system_tweaks(&mut self) {
        let cfg = self.cl.cfg.clone();
        if cfg.power_mode == PowerMode::BestPerformance
            && let Some(old) = tweaks::power_mode().filter(|m| m != tweaks::BEST_PERFORMANCE)
            && tweaks::set_power_mode(tweaks::BEST_PERFORMANCE)
        {
            log!("Power mode: {} -> Best performance", tweaks::power_mode_name(&old));
            self.with(|s| (s.original_power_overlay, s.power_changed) = (Some(old), true));
            self.save();
        }
        if cfg.pause_game_recording
            && let Some(c) = tweaks::pause_recording()
        {
            self.with(|s| s.registry_changes.push(c));
            self.save();
            log!("Game Bar background recording paused (takes effect for games started from now on)");
        }
        if cfg.stop_windows_services {
            if *control::ELEVATED {
                tweaks::stop_services(&tweaks::Stopping { close_list: cfg.list(List::Close), more: cfg.strip_windows }, |name| {
                    self.with(|s| s.stopped_services.push(name.into()));
                    self.save();
                });
            } else {
                log!("Windows services left running: PureFrame needs admin to pause them");
            }
        }
        self.close_taskbar();
    }

    /// Not for a boost started by hand until a game shows up: you'd need the taskbar to start your game.
    fn close_taskbar(&mut self) {
        let playing = self.session.as_ref().is_some_and(|s| !s.manual && !s.taskbar_closed);
        if !self.cl.cfg.close_taskbar || !playing {
            return;
        }
        self.with(|s| s.taskbar_closed = true); // saved first, in case something goes wrong right after
        self.save();
        let closing = taskbar::close();
        self.with(|s| s.taskbar_closed = closing);
        self.save();
    }

    // -------------------------------------------------------------- while the game runs

    fn track_games(&mut self, front: Option<Foreground>, now: Instant) {
        let ctx = self.context();
        let alive: HashSet<Key> = self.procs.iter().map(|p| p.key()).collect();
        let before = self.with(|s| {
            let n = s.games.len();
            s.games.retain(|g| alive.contains(&g.key()));
            n - s.games.len()
        });
        let roots: HashSet<u32> = self.session.iter().flat_map(|s| s.games.iter().map(|g| g.pid)).collect();

        // Anything the game starts belongs to the game (a launcher stub handing over to the real exe, for example).
        // Helpers that may outlive it (launchers, anti-cheat, Windows parts) don't keep the boost alive.
        let mut new: Vec<ProcRef> = vec![];
        let tree = Tree::new(&self.procs);
        for i in tree.descendants(&roots) {
            let p = &self.procs[i];
            let own = Context { games: HashSet::new(), ..ctx.clone() };
            let c = self.cl.classify(p, &own).0;
            if matches!(c, Category::App | Category::Background | Category::Runtime) && !known::looks_like_helper(p.lower()) {
                new.push(ProcRef { pid: p.pid, start_time: p.start, name: p.name().into() });
            }
        }
        // A second game, or the real game after a launcher.
        let mut started_playing = false;
        for g in self.detect(front, now) {
            if roots.contains(&g.key.0) || new.iter().any(|n| n.key() == g.key) {
                continue;
            }
            if self.with(|s| std::mem::take(&mut s.manual)) == Some(true) {
                self.with(|s| s.game_name = g.name.clone());
                started_playing = true;
                log!("Game detected during a boost you started: {}. Everything comes back when it closes.", g.name);
                (self.tell)(Event::Boost(Some(g.name.clone())));
            }
            self.raise_priority(g.key, &g.name);
            new.push(ProcRef { pid: g.key.0, start_time: g.key.1, name: g.name });
        }
        let changed = before.unwrap_or(0) > 0 || !new.is_empty();
        self.with(|s| s.games.extend(new));
        if changed {
            self.save();
        }
        if started_playing {
            self.close_taskbar();
        }

        let Some(s) = &self.session else { return };
        if s.manual || !s.games.is_empty() {
            self.game_gone = None;
            return;
        }
        let gone = *self.game_gone.get_or_insert(now);
        if now - gone >= Duration::from_secs(self.cl.cfg.game_exit_grace_seconds as u64) {
            let why = format!("{} closed", s.game_name);
            self.end_boost(&why, true);
        }
    }

    /// Programs that start up while the game runs get the same treatment.
    fn enforce(&mut self) {
        let mode = self.cl.cfg.enforce;
        let Some(s) = self.session.as_ref().filter(|_| mode != Enforce::Off) else { return };
        let settled = now_filetime() - 6 * 10_000_000; // give new apps time to show their window
        let paused: HashSet<Key> = s.suspended.iter().map(|x| x.key()).collect();
        if !self.procs.iter().any(|p| p.start > self.since_filetime && p.start <= settled && p.session == self.own_session) {
            return;
        }
        let tree = Tree::new(&self.procs);
        let plan = build(&self.cl, &tree, &self.context());
        let windows_games = self.windows_games.get().clone();
        let mut targets = vec![];
        for r in plan.roots() {
            let p = &self.procs[r];
            if p.start <= self.since_filetime || p.start > settled || paused.contains(&p.key()) {
                continue;
            }
            if mode == Enforce::BackgroundOnly {
                // Things you start yourself (from Start, the desktop or Explorer) are yours, even before their window
                // shows up. So is anything that looks like a game that's still loading.
                let yours = plan.entries[r].group.iter().any(|i| self.procs[*i].window)
                    || tree.parent(r).is_some_and(|x| self.procs[x].lower() == "explorer.exe")
                    || known::is_in_game_library(p.path_lower())
                    || p.path_lower().is_some_and(|x| windows_games.contains(x));
                if yours {
                    continue;
                }
            }
            let n = self.enforced.entry(p.lower().to_string()).or_insert(0);
            *n += 1;
            match *n {
                1..=3 => targets.push(r),
                4 => log!("{} keeps restarting, so PureFrame is leaving it alone this time", p.name()),
                _ => {}
            }
        }
        if !targets.is_empty() {
            log!("Keeping things clear: {} started during the game", count(targets.len(), "app"));
            let (closed, _) = self.execute(&plan, &targets, false);
            self.with(|s| s.closed_total += closed);
            self.save();
        }
    }

    /// If Wi-Fi or the cable's connection goes away during a boost, it gets everything back right then, just in case.
    fn watch_connection(&mut self) {
        if self.session.is_none() || self.hands_off || !self.connection.lost(&network::connected()) {
            return;
        }
        self.hands_off = true;
        let services = self.session.as_ref().map(|s| s.stopped_services.clone()).unwrap_or_default();
        log!("The internet connection dropped during the game");
        if !services.is_empty() {
            log!("Started {} again, in case that's why", count(tweaks::start_services(&services), "Windows service"));
            self.with(|s| s.stopped_services.clear());
            self.save();
        }
    }

    /// Windows Update and a few others start themselves again after a while.
    fn stop_services_again(&mut self) {
        let c = &self.cl.cfg;
        if self.session.is_none() || self.hands_off || !c.stop_windows_services || c.enforce == Enforce::Off || self.services_checked.elapsed() < Duration::from_secs(120) {
            return;
        }
        self.services_checked = Instant::now();
        let mut again = vec![];
        tweaks::stop_again(|n| again.push(n.to_string()));
        if !again.is_empty() {
            log!("Stopped again: {}", again.join(", "));
            self.with(|s| {
                again.retain(|a| !s.stopped_services.contains(a));
                s.stopped_services.extend(again);
            });
            self.save();
        }
    }

    // -------------------------------------------------------------- putting it all back

    fn user_restore(&mut self) {
        // Don't boost the same game again right away.
        let games: Vec<Key> = self.session.iter().flat_map(|s| s.games.iter().map(|g| g.key())).collect();
        self.ignored.extend(games);
        self.end_boost("you pressed Restore", true);
    }

    fn end_boost(&mut self, reason: &str, reopen: bool) {
        let Some(s) = self.session.take() else { return };
        log!("Restoring: {reason}.");
        let resumed = s.suspended.iter().rev().filter(|r| control::resume(r.key())).count();

        // Windows first, all of it at once: the taskbar and desktop, and next to that every service. Apps are opened with
        // the desktop's help, so they can only come after it.
        self.taskbar_owed |= s.taskbar_closed;
        let began = Instant::now();
        std::thread::scope(|t| {
            if !s.stopped_services.is_empty() {
                t.spawn(|| log!("Started {} again", count(tweaks::start_services(&s.stopped_services), "Windows service")));
            }
            if self.taskbar_owed && !self.leaving_windows {
                self.open_taskbar();
            }
        });
        if s.taskbar_closed && !self.taskbar_owed {
            log!("The taskbar and desktop are back after {:.1} s", began.elapsed().as_secs_f64());
        }

        for p in &s.priorities {
            control::set_priority((p.pid, p.start_time), p.original_priority_class);
        }
        for e in &s.efficiency {
            control::set_efficiency(e.key(), false);
        }
        s.registry_changes.iter().rev().for_each(tweaks::undo);
        if let Some(t) = s.original_transparency {
            tweaks::set_transparency(t);
        }
        if s.original_animations == Some(true) {
            tweaks::set_animations(true);
        }
        if let Some(old) = s.original_power_overlay.as_ref().filter(|_| s.power_changed) {
            tweaks::set_power_mode(old);
            log!("Power mode back to {}", tweaks::power_mode_name(old));
        }

        self.game_gone = None;
        self.enforced.clear();
        (self.tell)(Event::Boost(None));
        let apps: VecDeque<ClosedApp> =
            if reopen && self.cl.cfg.reopen_apps_after_game { reopen_order(&s.closed, self.cl.cfg.reopen_background_apps).into() } else { VecDeque::new() };
        if apps.len() > 1 {
            log!("Bringing {} back, one at a time", count(apps.len(), "app"));
        }
        let total = apps.len();
        // The first app waits until Windows has calmed down too.
        let now = (total > 0).then(|| (String::new(), Instant::now()));
        self.returning = Some(Returning { apps, total, opened: 0, resumed, now, seen: HashSet::new(), load: System::default() });
        self.save_returning();
    }

    /// One small step of bringing apps back: wait for the last one to settle, or open the next.
    fn reopen_step(&mut self) {
        let Some(mut r) = self.returning.take() else { return };
        self.scan(false);
        r.load.update();
        if let Some((name, since)) = &r.now {
            if self.cl.cfg.reopen_minimized {
                for w in self.windows.iter().filter(|w| w.is_app && self.procs.iter().any(|p| p.pid == w.pid && p.name().eq_ignore_ascii_case(name))) {
                    if r.seen.insert(w.hwnd as isize) {
                        control::minimize(w);
                    }
                }
            }
            let t = since.elapsed();
            if t < REOPEN_SHORTEST || (r.load.cpu > CALM_CPU && t < REOPEN_LONGEST) {
                self.returning = Some(r);
                return;
            }
            r.now = None;
        }
        while let Some(app) = r.apps.pop_front() {
            if self.is_running(&app) {
                continue; // it already came back by itself, or you opened it
            }
            if control::reopen(&app, self.cl.cfg.reopen_minimized) {
                log!("Reopened {}", app.name);
                r.opened += 1;
                r.now = Some((app.name, Instant::now()));
                self.returning = Some(r);
                self.save_returning();
                self.publish();
                return;
            }
            log!("Couldn't reopen {}", app.name);
        }
        self.finish_returning(r);
    }

    fn is_running(&self, app: &ClosedApp) -> bool {
        app.path.as_ref().is_some_and(|p| self.procs.iter().any(|x| x.path_lower() == Some(p.to_lowercase().as_str())))
    }

    /// If it doesn't work, it's tried again every 10 seconds until it does.
    fn open_taskbar(&mut self) {
        self.taskbar_owed = !taskbar::open();
        self.taskbar_tried = Instant::now();
        if self.taskbar_owed {
            log!("The taskbar isn't back yet, trying again in a moment. You can also press Ctrl+Shift+Esc, choose Run new task and type explorer");
        }
    }

    /// The same when nothing else is left to put back, so there's nothing left to remember either.
    fn bring_taskbar_back(&mut self) {
        self.open_taskbar();
        if !self.taskbar_owed && self.session.is_none() && self.returning.is_none() {
            let _ = std::fs::remove_file(&*SESSION_FILE);
        }
    }

    fn finish_returning(&mut self, r: Returning) {
        if self.taskbar_owed {
            let _ = Session { taskbar_closed: true, ..Default::default() }.save(&SESSION_FILE);
        } else {
            let _ = std::fs::remove_file(&*SESSION_FILE);
        }
        let msg = format!("Resumed {}, reopened {}.", count(r.resumed, "paused process"), count(r.opened, "app"));
        log!("Everything's back. {msg}");
        if self.cl.cfg.show_notifications {
            (self.tell)(Event::Notify("Everything's back".into(), msg));
        }
        self.publish();
        self.settle();
    }

    fn skip_reopening(&mut self) {
        if let Some(r) = self.returning.take() {
            if !r.apps.is_empty() {
                log!("Left {} closed", count(r.apps.len(), "app"));
            }
            self.finish_returning(r);
        }
    }

    /// PureFrame is closing, so there's no time to do it gently.
    fn reopen_rest_now(&mut self) {
        let Some(mut r) = self.returning.take() else { return };
        self.scan(false);
        for app in std::mem::take(&mut r.apps) {
            if !self.is_running(&app) && control::reopen(&app, self.cl.cfg.reopen_minimized) {
                r.opened += 1;
                std::thread::sleep(Duration::from_millis(200));
            }
        }
        self.finish_returning(r);
    }

    /// If PureFrame dies halfway, the next start carries on from here.
    fn save_returning(&self) {
        if let Some(r) = &self.returning {
            let s = Session { closed: r.apps.iter().cloned().collect(), taskbar_closed: self.taskbar_owed, ..Default::default() };
            if let Err(e) = s.save(&SESSION_FILE) {
                log!("Couldn't save what to put back later: {e}");
            }
        }
    }

    /// After a burst of work: hand the memory it took back to Windows.
    fn settle(&self) {
        if !self.visible {
            control::trim_self();
        }
    }

    fn recover(&mut self) {
        if let Some(old) = Session::load(&SESSION_FILE) {
            log!("PureFrame didn't close normally last time. Putting things back from then.");
            self.session = Some(old);
            self.end_boost("recovering from an unexpected exit", true);
        }
    }

    fn save(&self) {
        if let Some(s) = &self.session
            && let Err(e) = s.save(&SESSION_FILE)
        {
            log!("Couldn't save what to put back later: {e}");
        }
    }

    // -------------------------------------------------------------- what the window shows

    fn publish(&self) {
        if !self.visible {
            return;
        }
        let plan = build(&self.cl, &Tree::new(&self.procs), &self.context());
        let paused: HashSet<Key> = self.session.iter().flat_map(|s| s.suspended.iter().map(|x| x.key())).collect();
        let mut by_name: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, p) in self.procs.iter().enumerate() {
            if p.pid != 0 {
                by_name.entry(p.lower()).or_default().push(i);
            }
        }
        let trims = self.cl.cfg.trim_paused_apps_memory;
        let rows = by_name
            .into_values()
            .map(|items| {
                // The game, or the biggest group's top process, or the biggest process speaks for all of them.
                let rank = |i: &&usize| (plan.entries[**i].category == Category::Game, plan.entries[**i].is_root, self.procs[**i].ram);
                let lead = *items.iter().max_by_key(rank).unwrap();
                let (e, p) = (&plan.entries[lead], &self.procs[lead]);
                let sum = |f: fn(&Proc) -> u64| items.iter().map(|i| f(&self.procs[*i])).sum::<u64>();
                let (mut frees_ram, mut frees_vram) = (0, 0);
                for i in &items {
                    let a = plan.entries[*i].action;
                    if a == Action::Close || (a == Action::Suspend && trims) {
                        frees_ram += self.procs[*i].ram;
                    }
                    if a == Action::Close {
                        frees_vram += self.procs[*i].vram;
                    }
                }
                Row {
                    name: p.name().into(),
                    count: items.len(),
                    path: p.exe.path.clone(),
                    category: e.category,
                    action: e.action,
                    reason: e.reason.clone(),
                    paused: items.iter().any(|i| paused.contains(&self.procs[*i].key())),
                    cpu: items.iter().map(|i| self.procs[*i].cpu).sum(),
                    ram: sum(|p| p.ram),
                    vram: sum(|p| p.vram),
                    gpu: items.iter().map(|i| self.procs[*i].gpu).sum::<f64>().min(100.0),
                    frees_ram,
                    frees_vram,
                }
            })
            .collect();
        (self.tell)(Event::Snapshot(Box::new(Snapshot {
            rows,
            cpu: self.sys.cpu,
            threads: std::thread::available_parallelism().map_or(1, |n| n.get()),
            ram_total: self.sys.ram_total,
            ram_installed: self.sys.ram_installed,
            ram_free: self.sys.ram_free,
            ram_kernel: self.sys.ram_kernel,
            gpu_ok: self.gpu.available(),
            gpu_name: self.gpu.name.clone(),
            gpu_load: self.gpu.load,
            vram_total: self.gpu.vram_total,
            vram_used: self.gpu.vram_used,
            boost: self.session.as_ref().map(|s| Boost {
                game: s.game_name.clone(),
                manual: s.manual,
                since: self.since,
                closed: s.closed_total,
                paused: s.suspended.iter().map(|x| x.name.to_lowercase()).collect::<HashSet<_>>().len(),
                ram_freed: s.ram_freed,
                vram_freed: s.vram_freed,
            }),
            returning: self.returning.as_ref().filter(|r| r.total > 0).map(|r| Progress {
                opened: r.opened,
                total: r.total,
                now: r.now.as_ref().map(|n| n.0.clone()).unwrap_or_default(),
            }),
        })));
    }
}

/// "1 app", "3 apps", "2 paused processes".
fn count(n: usize, what: &str) -> String {
    match n {
        1 => format!("1 {what}"),
        _ if what.ends_with('s') => format!("{n} {what}es"),
        _ => format!("{n} {what}s"),
    }
}

fn label(members: &[Proc]) -> String {
    let n = members[0].name();
    if members.len() > 1 { format!("{n} ({} processes)", members.len()) } else { n.to_string() }
}

/// Ends a whole group. True if its top process is gone.
fn end_all(members: &[Proc]) -> bool {
    let done: Vec<bool> = members.iter().map(|m| control::terminate(m.key())).collect();
    done[0]
}

/// The settings file can be saved from any thread.
pub fn save_config(cfg: &Config) {
    if let Err(e) = cfg.save(&CONFIG_FILE) {
        log!("Couldn't save your settings: {e}");
    }
}
