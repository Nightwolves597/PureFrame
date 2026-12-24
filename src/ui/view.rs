//! What the window looks like. Each paint draws the whole page and notes what can be clicked where; clicking,
//! the keyboard and screen readers all work from those notes.

use super::canvas::{rect, Align, Canvas, Font, Rect};
use super::color::*;
use super::settings::{Item, ITEMS};
use crate::core::config::List;
use crate::core::update::Update;
use crate::core::{bytes, duration, percent, reserved_ram, size, Action, Category, Config};
use crate::engine::{Row, Snapshot};
use crate::win::instance::VERSION;
use std::collections::{HashMap, VecDeque};
use windows_sys::Win32::UI::WindowsAndMessaging::HICON;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Page {
    Home,
    Usage,
    Lists,
    Settings,
    Activity,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Metric {
    Ram,
    Vram,
    Cpu,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Column {
    Name,
    Kind,
    Action,
    Ram,
    Vram,
    Cpu,
    Gpu,
}

/// Something you can click.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    Go(Page),
    Boost,
    Restore,
    SkipReopening,
    AutoStart,
    /// "Yes" to the question about it. Its own thing, because screen readers can't have two controls that are the same.
    YesAutoStart,
    AutoBoost,
    /// Looks for a new version, or installs the one that was found.
    Update,
    Admin,
    CloseNote,
    Sort(Column),
    WindowsToo,
    /// Opens the menu of a program: keep, close, pause, is a game...
    Rule(String),
    /// Closes a program right now.
    Close(String),
    /// Lists the biggest users of something first (the big readings).
    Rank(Column),
    Measure(Metric),
    ShowList(List),
    AddToList,
    RemoveFromList(String),
    Toggle(usize),
    Choose(usize, usize),
    Nudge(usize, i32),
    OpenLogs,
    OpenConfig,
    ScrollBar,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Button,
    Tab,
    Switch,
    Radio,
}

/// Where something clickable is, and what a screen reader calls it.
#[derive(Clone, Debug)]
pub struct Spot {
    pub at: Rect,
    pub act: Act,
    pub name: String,
    pub role: Role,
    pub on: bool,
}

pub struct View {
    pub page: Page,
    pub snap: Option<Box<Snapshot>>,
    pub cfg: Config,
    pub auto_start: bool,
    pub elevated: bool,
    /// Asks once whether PureFrame should start with Windows.
    pub note: bool,
    pub update: Update,
    pub logo: HICON,
    pub log: Vec<String>,
    pub cpu: VecDeque<f32>,
    pub gpu: VecDeque<f32>,
    pub sort: (Column, bool),
    pub metric: Metric,
    pub list: List,
    pub scroll: HashMap<Page, f32>,
    pub hover: Option<Act>,
    pub pressed: Option<Act>,
    /// Set while moving around with the keyboard.
    pub focus: Option<Act>,
    /// Programs being closed right now, because you pressed their X.
    pub closing: Vec<String>,

    // ---- written by every paint
    pub spots: Vec<Spot>,
    /// Where the "add a program" box goes, on the page that has one.
    pub edit_at: Option<Rect>,
    scroll_max: f32,
    scroll_view: f32,
}

pub const SIDEBAR: f32 = 200.0;
const PAD: f32 = 24.0;
const ROW: f32 = 34.0;

/// Different kinds of program on the Usage page. Neighbours are easy to tell apart, also without red-green vision.
const KINDS: [u32; 8] = [0x2CD4EF, 0x9A7BFF, 0xF2B84B, 0x5B8DEF, 0xF58FB5, 0x4ADE9C, 0xE07B53, 0xB9C46A];
/// Past the last color they're all the same grey: small pieces, and a repeated color would be misleading.
fn kind_color(i: usize) -> u32 {
    KINDS.get(i).copied().unwrap_or(0x8791A8)
}
const SYSTEM: u32 = 0x5C6883;
const RESERVED: u32 = 0x26304A;
const CACHED: u32 = 0x3C4660;

impl View {
    pub fn new(cfg: Config, elevated: bool, auto_start: bool, logo: HICON) -> View {
        View {
            page: Page::Home,
            snap: None,
            cfg,
            auto_start,
            elevated,
            note: false,
            update: Update::Idle,
            logo,
            log: vec![],
            cpu: VecDeque::new(),
            gpu: VecDeque::new(),
            sort: (Column::Vram, true),
            metric: Metric::Ram,
            list: List::Games,
            scroll: HashMap::new(),
            hover: None,
            pressed: None,
            focus: None,
            closing: vec![],
            spots: vec![],
            edit_at: None,
            scroll_max: 0.0,
            scroll_view: 0.0,
        }
    }

    pub fn update(&mut self, s: Box<Snapshot>) {
        for (list, v) in [(&mut self.cpu, s.cpu), (&mut self.gpu, s.gpu_load)] {
            list.push_back(v as f32 / 100.0);
            if list.len() > 60 {
                list.pop_front();
            }
        }
        self.snap = Some(s);
    }

    pub fn scroll_by(&mut self, d: f32) {
        let max = self.scroll_max;
        let s = self.scroll.entry(self.page).or_insert(0.0);
        *s = (*s + d).clamp(0.0, max);
    }
    /// Moves the page as far as dragging the scroll bar by `d` should.
    pub fn drag_scroll(&mut self, d: f32) {
        let view = self.scroll_view.max(1.0);
        self.scroll_by(d * (self.scroll_max + view) / view);
    }
    pub fn page_height(&self) -> f32 {
        self.scroll_view
    }

    pub fn at(&self, x: f32, y: f32) -> Option<&Spot> {
        self.spots.iter().rev().find(|s| s.at.contains(x, y))
    }

    /// Windows' own programs light up to say what they are, but clicking them does nothing.
    pub fn hover_works(&self) -> bool {
        self.spots.iter().any(|s| Some(&s.act) == self.hover.as_ref() && !s.name.is_empty())
    }

    // -------------------------------------------------------------- pieces

    fn spot(&mut self, c: &Canvas, at: Rect, act: Act, name: impl Into<String>, role: Role, on: bool) {
        let at = c.clipped(&at);
        if at.w > 0.0 && at.h > 0.0 {
            self.spots.push(Spot { at, act, name: name.into(), role, on });
        }
    }
    fn hot(&self, a: &Act) -> bool {
        self.hover.as_ref() == Some(a) && self.pressed.as_ref().is_none_or(|p| p == a)
    }
    fn ring(&self, c: &mut Canvas, r: Rect, radius: f32, a: &Act) {
        if self.focus.as_ref() == Some(a) {
            c.outline(r.inset(-3.0, -3.0), radius + 3.0, 2.0, CYAN);
        }
    }

    fn button(&mut self, c: &mut Canvas, right: f32, y: f32, label: &str, act: Act, primary: bool) -> f32 {
        let w = c.width(label, Font::Strong) + 32.0;
        let r = rect(right - w, y, w, 34.0);
        let (hot, down) = (self.hot(&act), self.pressed.as_ref() == Some(&act));
        let bg = match (primary, hot, down) {
            (true, _, true) => 0x1FB5CE,
            (true, true, _) => 0x5FE2F6,
            (true, ..) => CYAN,
            (_, true, false) => HOVER,
            _ => RAISED,
        };
        c.round(r, 8.0, bg);
        c.text(r, label, Font::Strong, if primary { BG } else { TEXT }, Align::Center);
        self.ring(c, r, 8.0, &act);
        self.spot(c, r, act, label, Role::Button, false);
        r.x
    }

    fn switch(&mut self, c: &mut Canvas, x: f32, y: f32, on: bool, act: &Act) {
        let r = rect(x, y, 36.0, 20.0);
        let hot = self.hot(act);
        let bg = if on { if hot { 0x5FE2F6 } else { CYAN } } else if hot { STAYS } else { 0x343E57 };
        c.round(r, 10.0, bg);
        let knob = if on { r.right() - 17.0 } else { r.x + 3.0 };
        c.round(rect(knob, y + 3.0, 14.0, 14.0), 7.0, if on { BG } else { 0xC9D1E0 });
        self.ring(c, r, 10.0, act);
    }

    /// A row of choices of which one is on. Returns where it ends.
    fn choices(&mut self, c: &mut Canvas, x: f32, y: f32, items: &[(String, Act, bool)], role: Role) -> f32 {
        let widths: Vec<f32> = items.iter().map(|i| c.width(&i.0, Font::Strong) + 24.0).collect();
        let total: f32 = widths.iter().sum::<f32>() + 6.0;
        c.round(rect(x, y, total, 32.0), 9.0, 0x151B29);
        let mut at = x + 3.0;
        for ((label, act, on), w) in items.iter().zip(widths) {
            let r = rect(at, y + 3.0, w, 26.0);
            if *on || self.hot(act) {
                c.round(r, 7.0, if *on { 0x2B3650 } else { RAISED });
            }
            c.text(r, label, if *on { Font::Strong } else { Font::Body }, if *on { TEXT } else { MUTED }, Align::Center);
            self.ring(c, r, 7.0, act);
            self.spot(c, r, act.clone(), label.clone(), role, *on);
            at += w;
        }
        x + total
    }

    /// Starts a part of the page that scrolls. Returns how far it's scrolled.
    fn begin_scroll(&mut self, c: &mut Canvas, area: Rect, height: f32) -> f32 {
        self.scroll_view = area.h;
        self.scroll_max = (height - area.h).max(0.0);
        self.scroll_by(0.0); // the page may have become shorter
        let at = self.scroll[&self.page];
        if self.scroll_max > 0.0 {
            let len = (area.h * area.h / height).max(32.0);
            let y = area.y + (area.h - len) * at / self.scroll_max;
            let grab = rect(area.right() + 4.0, y, 14.0, len);
            let hot = self.hot(&Act::ScrollBar) || self.pressed == Some(Act::ScrollBar);
            c.round(rect(grab.x + 4.0, y, 5.0, len), 2.5, if hot { STAYS } else { 0x2C364D });
            self.spots.push(Spot { at: grab, act: Act::ScrollBar, name: String::new(), role: Role::Button, on: false });
        }
        c.clip(area);
        at
    }

    fn title(&mut self, c: &mut Canvas, page: Rect, s: &str) {
        c.text(rect(page.x, PAD - 4.0, page.w, 34.0), s, Font::Title, TEXT, Align::Left);
    }

    // -------------------------------------------------------------- the whole window

    pub fn paint(&mut self, c: &mut Canvas) {
        self.spots.clear();
        self.edit_at = None;
        (self.scroll_max, self.scroll_view) = (0.0, 0.0);
        let all = c.size();
        c.fill(all, BG);
        self.sidebar(c, rect(0.0, 0.0, SIDEBAR, all.h));
        let page = rect(SIDEBAR + PAD, 0.0, all.w - SIDEBAR - 2.0 * PAD, all.h);
        match self.page {
            Page::Home => self.home(c, page),
            Page::Usage => self.usage(c, page),
            Page::Lists => self.lists(c, page),
            Page::Settings => self.settings(c, page),
            Page::Activity => self.activity(c, page),
        }
    }

    fn sidebar(&mut self, c: &mut Canvas, r: Rect) {
        c.fill(r, SIDE);
        c.icon(self.logo, 20.0, 20.0, 30.0);
        c.text(rect(60.0, 20.0, 130.0, 30.0), "PureFrame", Font::Number, TEXT, Align::Left);
        let pages = [
            (Page::Home, "\u{E80F}", "Home"),
            (Page::Usage, "\u{E9D9}", "Usage"),
            (Page::Lists, "\u{E8FD}", "Your lists"),
            (Page::Settings, "\u{E713}", "Settings"),
            (Page::Activity, "\u{E81C}", "Activity"),
        ];
        let mut y = 76.0;
        for (p, icon, label) in pages {
            let act = Act::Go(p);
            let on = self.page == p;
            let b = rect(10.0, y, r.w - 20.0, 36.0);
            if on || self.hot(&act) {
                c.round(b, 8.0, if on { RAISED } else { 0x141A27 });
            }
            c.text(rect(b.x + 12.0, y, 20.0, 36.0), icon, Font::Icon, if on { CYAN } else { MUTED }, Align::Left);
            c.text(rect(b.x + 42.0, y, 120.0, 36.0), label, if on { Font::Strong } else { Font::Body }, if on { TEXT } else { MUTED }, Align::Left);
            self.ring(c, b, 8.0, &act);
            self.spot(c, b, act, label, Role::Tab, on);
            y += 40.0;
        }

        let mut y = r.h - 28.0;
        if let Update::Available(new) = &self.update {
            let label = format!("Update to {}", new.version);
            y -= 14.0;
            let b = rect(16.0, y, r.w - 32.0, 32.0);
            let hot = self.hot(&Act::Update);
            c.round(b, 8.0, if hot { 0x5FE2F6 } else { CYAN });
            c.text(b, &label, Font::Strong, BG, Align::Center);
            self.ring(c, b, 8.0, &Act::Update);
            self.spot(c, b, Act::Update, label, Role::Button, false);
            y -= 4.0;
        } else {
            let (label, color) = match &self.update {
                Update::Checking => ("Checking...".to_string(), MUTED),
                Update::Latest => ("You have the latest".into(), GREEN),
                Update::Downloading(p) => (format!("Downloading... {p}%"), MUTED),
                Update::Ready(_) => ("Restarting...".into(), MUTED),
                Update::Failed(_) => ("Didn't work. Try again".into(), CYAN),
                _ => ("Check for updates".into(), CYAN),
            };
            let b = rect(20.0, y, r.w - 36.0, 18.0);
            let idle = !self.update.is_busy();
            c.text(b, &label, Font::Small, if idle && self.hot(&Act::Update) { TEXT } else { color }, Align::Left);
            if idle {
                self.ring(c, b, 3.0, &Act::Update);
                self.spot(c, b, Act::Update, if self.update == Update::Latest { "Check for updates".into() } else { label }, Role::Button, false);
            }
        }
        y -= 20.0;
        c.text(rect(20.0, y, 160.0, 16.0), &format!("Version {VERSION}"), Font::Small, 0x77819A, Align::Left);
        if !self.elevated {
            y -= 62.0;
            c.paragraph(rect(20.0, y, r.w - 36.0, 32.0), "Not running as admin, so Windows services stay on.", Font::Small, MUTED);
            let act = Act::Admin;
            let b = rect(20.0, y + 33.0, 104.0, 18.0);
            c.text(b, "Restart as admin", Font::Small, if self.hot(&act) { TEXT } else { CYAN }, Align::Left);
            self.ring(c, b, 3.0, &act);
            self.spot(c, b, act, "Restart as admin", Role::Button, false);
        }
        y -= 38.0;
        let act = Act::AutoStart;
        c.text(rect(20.0, y, 120.0, 20.0), "Start with Windows", Font::Small, TEXT, Align::Left);
        self.switch(c, r.w - 54.0, y, self.auto_start, &act);
        self.spot(c, rect(14.0, y - 5.0, r.w - 28.0, 30.0), act, "Start with Windows", Role::Switch, self.auto_start);
        y -= 32.0;
        let act = Act::AutoBoost;
        c.text(rect(20.0, y, 120.0, 20.0), "Boost automatically", Font::Small, TEXT, Align::Left);
        self.switch(c, r.w - 54.0, y, self.cfg.auto_boost, &act);
        self.spot(c, rect(14.0, y - 5.0, r.w - 28.0, 30.0), act, "Boost automatically", Role::Switch, self.cfg.auto_boost);
    }

    // -------------------------------------------------------------- home

    fn home(&mut self, c: &mut Canvas, page: Rect) {
        let mut y = PAD;
        if self.note {
            let r = rect(page.x, y, page.w, 46.0);
            c.round(r, 10.0, 0x12263A);
            c.text(rect(r.x + 16.0, y, r.w - 240.0, 46.0),
                "Start with Windows, hidden in the tray, so it's there for every game?", Font::Body, TEXT, Align::Left);
            let x = self.button(c, r.right() - 6.0, y + 6.0, "Yes, start it", Act::YesAutoStart, true);
            self.button(c, x - 6.0, y + 6.0, "No", Act::CloseNote, false);
            y += 58.0;
        }
        let Some(s) = self.snap.take() else {
            c.text(rect(page.x, y, page.w, 40.0), "Looking at what's running...", Font::Body, MUTED, Align::Left);
            return;
        };

        // The frame: what your game gets.
        let on = s.boost.is_some();
        let r = rect(page.x, y, page.w, 270.0);
        c.round(r, 14.0, PANEL);
        let (from, to) = if on { (CYAN, VIOLET) } else { (0x3A4662, 0x3A4662) };
        c.corners(r, 14.0, 34.0, 3.0, from, to);
        let inner = r.inset(26.0, 22.0);

        let (closes, pauses) = [Action::Close, Action::Suspend].map(|a| s.rows.iter().filter(|r| r.action == a).count()).into();
        let (head, sub, dot) = match (&s.boost, &s.returning) {
            (None, Some(p)) => {
                let now = if p.now.is_empty() { String::new() } else { format!(" Opening {}.", trim_exe(&p.now)) };
                ("Bringing your apps back".into(), format!("{} of {}.{now} One at a time, so your PC stays smooth.", p.opened, p.total), CYAN)
            }
            (Some(b), _) => {
                let t = duration(b.since.elapsed().as_secs());
                let n = if b.manual { "Boost is on".to_string() } else { format!("Boosting {}", trim_exe(&b.game)) };
                (n, format!("{t} so far. {} closed, {} paused. It all comes back when {}.", b.closed, b.paused,
                    if b.manual { "you press Restore" } else { "you quit the game" }), CYAN)
            }
            _ if !self.cfg.auto_boost => ("Automatic boost is off".into(), "Press Boost now, or Ctrl+Alt+Shift+B in a game.".into(), MUTED),
            _ => ("Ready for your next game".into(),
                match (closes, pauses) {
                    (0, 0) => "Nothing running that would get in its way.".into(),
                    (_, 0) => format!("When one starts, {}.", count(closes, "app closes", "apps close")),
                    (0, _) => format!("When one starts, {}.", count(pauses, "app pauses", "apps pause")),
                    _ => format!("When one starts, {} and {}.", count(closes, "app closes", "apps close"), count(pauses, "pauses", "pause")),
                }, GREEN),
        };
        let left = if on {
            self.button(c, inner.right(), inner.y, "Restore everything", Act::Restore, true)
        } else if s.returning.is_some() {
            self.button(c, inner.right(), inner.y, "Skip the rest", Act::SkipReopening, false)
        } else {
            self.button(c, inner.right(), inner.y, "Boost now", Act::Boost, true)
        };
        c.round(rect(inner.x, inner.y + 11.0, 8.0, 8.0), 4.0, dot);
        let w = left - inner.x - 34.0;
        c.text(rect(inner.x + 18.0, inner.y - 1.0, w, 32.0), &head, Font::Title, TEXT, Align::Left);
        c.text(rect(inner.x + 18.0, inner.y + 30.0, w, 20.0), &sub, Font::Body, MUTED, Align::Left);

        // The four readings. Pressing one lists what's using it the most.
        let (ram, vram) = s.rows.iter().fold((0, 0), |a, r| (a.0 + r.frees_ram, a.1 + r.frees_vram));
        let freed = s.boost.as_ref().map(|b| (b.ram_freed, b.vram_freed));
        let (used, vram_total) = (s.ram_total.saturating_sub(s.ram_free), s.vram_total.max(s.vram_used));
        let memory = |used: u64, total: u64, back: u64, freed: Option<u64>| Reading {
            value: bytes(used),
            about: format!("of {}  \u{B7}  {:.0}%", size(total), used as f64 / total.max(1) as f64 * 100.0),
            gain: match freed {
                Some(f) => format!("{} freed", bytes(f)),
                None => format!("Games get {} back", bytes(back.min(used))),
            },
            bar: Some((used, total, if freed.is_some() { 0 } else { back.min(used) })),
            taken: 0,
        };
        // The whole 16 GB you bought, and the part of it the hardware keeps for itself.
        let mut ram_now = memory(used, s.ram_installed.max(s.ram_total), ram, freed.map(|f| f.0));
        if let Some(r) = reserved_ram(s.ram_installed, s.ram_total) {
            ram_now.about = format!("of {}  \u{B7}  {} reserved", size(s.ram_installed), bytes(r));
            ram_now.taken = r;
        }
        let load = |v: f64, about: String| Reading { value: format!("{v:.0}%"), about, gain: String::new(), bar: None, taken: 0 };
        let gpu = short_gpu(&s.gpu_name);
        let unknown = || Reading { value: "\u{2013}".into(), about: "Not reported by the driver".into(), gain: String::new(), bar: Some((0, 1, 0)), taken: 0 };
        let readings = [
            ("RAM", Column::Ram, ram_now),
            ("CPU", Column::Cpu, load(s.cpu, format!("{} threads", s.threads))),
            ("GPU", Column::Gpu, if s.gpu_ok { load(s.gpu_load, gpu) } else { unknown() }),
            ("VRAM", Column::Vram, if s.gpu_ok && vram_total > 0 { memory(s.vram_used, vram_total, vram, freed.map(|f| f.1)) } else { unknown() }),
        ];
        let w = (inner.w - 3.0 * 12.0) / 4.0;
        for (i, (name, col, reading)) in readings.into_iter().enumerate() {
            let at = rect(inner.x + i as f32 * (w + 12.0), inner.y + 66.0, w, inner.bottom() - inner.y - 66.0);
            self.reading(c, at, name, col, &reading);
        }
        self.apps(c, rect(page.x, r.bottom() + 18.0, page.w, page.h - r.bottom() - 18.0), &s);
        self.snap = Some(s);
    }

    fn reading(&mut self, c: &mut Canvas, r: Rect, name: &str, col: Column, v: &Reading) {
        let act = Act::Rank(col);
        let bg = if self.hot(&act) { 0x202941 } else { 0x182033 };
        c.round(r, 10.0, bg);
        if self.sort == (col, true) {
            c.outline(r, 10.0, 1.0, 0x3D4B6B);
        }
        let i = r.inset(14.0, 10.0);
        c.text(rect(i.x, i.y, i.w, 18.0), name, Font::Strong, MUTED, Align::Left);
        // The unit is smaller, so the number itself can be as big as possible.
        let split = v.value.find([' ', '%']).unwrap_or(v.value.len());
        let (number, unit) = v.value.split_at(split);
        let w = c.width(number, Font::Huge);
        c.text(rect(i.x - 2.0, i.y + 16.0, w + 4.0, 52.0), number, Font::Huge, TEXT, Align::Left);
        c.text(rect(i.x + w + 3.0, i.y + 33.0, 40.0, 30.0), unit.trim(), Font::Number, MUTED, Align::Left);
        c.text(rect(i.x, i.y + 69.0, i.w, 18.0), &v.about, Font::Small, MUTED, Align::Left);
        match v.bar {
            Some(b) => {
                let bar = rect(i.x, i.y + 94.0, i.w, 10.0);
                memory_bar(c, bar, b, bg);
                if v.taken > 0 {
                    let w = (v.taken as f64 / b.1.max(1) as f64) as f32 * bar.w;
                    c.clip(rect(bar.right() - w, bar.y, w, bar.h));
                    c.round(bar, 5.0, bg);
                    c.outline(bar, 5.0, 1.0, 0x4A5672);
                    c.unclip();
                }
                c.text(rect(i.x, i.y + 109.0, i.w, 18.0), &v.gain, Font::Small, CYAN, Align::Left);
            }
            None => {
                let (past, color) = if col == Column::Cpu { (&self.cpu, 0x5B8DEF) } else { (&self.gpu, VIOLET) };
                let mut points = vec![0.0; 60 - past.len()];
                points.extend(past);
                c.spark(rect(i.x, i.y + 92.0, i.w, r.bottom() - i.y - 102.0), &points, color);
            }
        }
        self.ring(c, r, 10.0, &act);
        self.spot(c, r, act, format!("{name}: {} {}", v.value, v.about), Role::Button, false);
    }

    fn apps(&mut self, c: &mut Canvas, r: Rect, s: &Snapshot) {
        let windows_too = self.cfg.show_windows_processes;
        let mut rows: Vec<&Row> = s.rows.iter().filter(|r| windows_too || r.category != Category::Critical).collect();
        let (col, down) = self.sort;
        rows.sort_by(|a, b| {
            let by = match col {
                Column::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()).reverse(),
                Column::Kind => a.category.label().cmp(b.category.label()).reverse(),
                Column::Action => doing(a).0.cmp(doing(b).0).reverse(),
                Column::Ram => a.ram.cmp(&b.ram),
                Column::Vram => a.vram.cmp(&b.vram),
                Column::Cpu => a.cpu.total_cmp(&b.cpu),
                Column::Gpu => a.gpu.total_cmp(&b.gpu),
            };
            let by = if down { by.reverse() } else { by };
            by.then(b.ram.cmp(&a.ram)).then_with(|| a.name.cmp(&b.name))
        });

        c.text(rect(r.x, r.y, 200.0, 24.0), "Running now", Font::Strong, TEXT, Align::Left);
        let act = Act::WindowsToo;
        self.switch(c, r.right() - 36.0, r.y + 2.0, windows_too, &act);
        let label = "Show Windows' own";
        let w = c.width(label, Font::Small);
        c.text(rect(r.right() - 46.0 - w, r.y, w, 24.0), label, Font::Small, MUTED, Align::Left);
        self.spot(c, rect(r.right() - 46.0 - w, r.y, w + 46.0, 24.0), act, label, Role::Switch, windows_too);

        let cols = columns(r.x, r.w);
        let head = r.y + 30.0;
        for (i, (col, label)) in COLUMNS.iter().enumerate() {
            let (x, w) = cols[i];
            let act = Act::Sort(*col);
            let on = self.sort.0 == *col;
            let color = if on || self.hot(&act) { TEXT } else { MUTED };
            let arrow = if self.sort.1 { "\u{2193}" } else { "\u{2191}" };
            let text = match (on, i >= 3) {
                (false, _) => label.to_string(),
                (true, true) => format!("{arrow} {label}"), // keeps the word above its numbers
                (true, false) => format!("{label} {arrow}"),
            };
            c.text(rect(x, head, w, 26.0), &text, Font::Small, color, if i >= 3 { Align::Right } else { Align::Left });
            self.ring(c, rect(x, head + 2.0, w, 22.0), 3.0, &act);
            self.spot(c, rect(x, head, w, 26.0), act, format!("Sort by {label}"), Role::Button, on);
        }
        c.fill(rect(r.x, head + 27.0, r.w, 1.0), LINE);

        let area = rect(r.x, head + 28.0, r.w, r.h - 58.0 - 32.0);
        let at = self.begin_scroll(c, area, rows.len() as f32 * ROW);
        let mut about = None;
        for (i, row) in rows.iter().enumerate() {
            let y = area.y + i as f32 * ROW - at;
            if y + ROW < area.y || y > area.bottom() {
                continue;
            }
            let act = Act::Rule(row.name.clone());
            let line = rect(r.x, y, r.w, ROW);
            let fixed = matches!(row.category, Category::Critical | Category::Own);
            let close = Act::Close(row.name.clone());
            if self.hot(&act) || self.hot(&close) {
                c.round(line.inset(0.0, 1.0), 6.0, PANEL);
                about = Some((*row, self.hot(&close)));
            }
            let cell = |i: usize| rect(cols[i].0, y, cols[i].1, ROW);
            let n = cell(0);
            let name = shown_name(row);
            c.text(n, name, Font::Body, TEXT, Align::Left);
            if row.count > 1 {
                let w = c.width(name, Font::Body) + 8.0;
                if w < n.w - 20.0 {
                    c.text(rect(n.x + w, y, n.w - w, ROW), &format!("\u{D7}{}", row.count), Font::Small, 0x77819A, Align::Left);
                }
            }
            c.text(cell(1), row.category.label(), Font::Body, MUTED, Align::Left);
            let (what, color) = if self.closing.contains(&row.name) { ("Closing...", RED) } else { doing(row) };
            c.text(cell(2), what, Font::Strong, color, Align::Left);
            if !row.category.is_locked() {
                let w = c.width(what, Font::Strong) + 6.0;
                c.text(rect(cell(2).x + w, y + 1.0, 14.0, ROW), "\u{E70D}", Font::SmallIcon, 0x77819A, Align::Left);
            }
            for (i, (text, any)) in [
                (bytes(row.ram), true),
                (bytes(row.vram), row.vram > 0),
                (percent(row.cpu), row.cpu >= 0.05),
                (percent(row.gpu), row.gpu >= 0.05),
            ]
            .into_iter()
            .enumerate()
            {
                c.text(cell(3 + i), if any { &text } else { "\u{2013}" }, Font::Body, if any { TEXT } else { 0x4A5469 }, Align::Right);
            }
            let closing = self.closing.contains(&row.name);
            self.ring(c, line.inset(3.0, 4.0), 4.0, &act);
            let spoken = format!("{}, {}, {}, {} RAM", row.name, row.category.label(), what, bytes(row.ram));
            // Windows itself can't be changed, but pointing at it still says what it is.
            self.spot(c, line, act, if fixed { String::new() } else { spoken }, Role::Button, false);
            if !row.category.is_locked() && !closing {
                let b = rect(r.right() - 30.0, y + 4.0, 26.0, ROW - 8.0);
                let hot = self.hot(&close);
                if hot {
                    c.round(b, 6.0, 0x4A2230);
                }
                c.text(b, "\u{E711}", Font::SmallIcon, if hot { RED } else { 0x77819A }, Align::Center);
                self.ring(c, b.inset(2.0, 2.0), 4.0, &close);
                self.spot(c, b, close, format!("Close {name} now"), Role::Button, false);
            }
        }
        c.unclip();

        let foot = rect(r.x, area.bottom() + 6.0, r.w, 20.0);
        let text = match about {
            Some((r, true)) => format!("Close {} now. It stays closed until you open it again.", shown_name(r)),
            Some((r, false)) => format!("{}. {}", r.reason, r.path.as_deref().unwrap_or("")),
            None => "Click an app to choose what happens when a game starts. The X closes it now, whatever it says.".into(),
        };
        c.text(foot, &text, Font::Small, MUTED, Align::Left);
    }

    // -------------------------------------------------------------- usage

    fn usage(&mut self, c: &mut Canvas, page: Rect) {
        self.title(c, page, "Usage");
        let Some(s) = self.snap.take() else { return };
        let m = self.metric;
        let tabs = [(Metric::Ram, "RAM"), (Metric::Vram, "Video memory"), (Metric::Cpu, "CPU")].map(|(k, l)| (l.to_string(), Act::Measure(k), k == m));
        self.choices(c, page.x, 64.0, &tabs, Role::Tab);

        let val = |r: &Row| match m {
            Metric::Ram => r.ram as f64,
            Metric::Vram => r.vram as f64,
            Metric::Cpu => r.cpu,
        };
        let show = |v: f64| if m == Metric::Cpu { percent(v) } else { bytes(v as u64) };

        // Everything of one kind together, biggest first.
        let mut kinds: Vec<(&'static str, Vec<&Row>, f64)> = vec![];
        for r in s.rows.iter().filter(|r| val(r) > 0.001) {
            let k = r.category.label();
            match kinds.iter_mut().find(|x| x.0 == k) {
                Some(x) => (x.1.push(r), x.2 += val(r)).0,
                None => kinds.push((k, vec![r], val(r))),
            }
        }
        kinds.sort_by(|a, b| b.2.total_cmp(&a.2));
        let owned: f64 = kinds.iter().map(|k| k.2).sum();

        // The parts that aren't a program.
        let mut rest: Vec<(&str, f64, u32, &str)> = vec![];
        let (total, head) = match m {
            Metric::Cpu => {
                let other = (s.cpu - owned).max(0.0);
                rest.push(("Windows kernel and drivers", other, SYSTEM, "CPU time no program owns"));
                rest.push(("Idle", 100.0 - s.cpu.max(owned), 0, "Not used"));
                (100.0, format!("{} busy, {} threads", percent(s.cpu), s.threads))
            }
            Metric::Ram => {
                let used = s.ram_total.saturating_sub(s.ram_free) as f64;
                let kernel = (s.ram_kernel as f64).min((used - owned).max(0.0));
                rest.push(("Windows kernel and drivers", kernel, SYSTEM, "Held by Windows itself"));
                rest.push(("Shared and cached", (used - owned - kernel).max(0.0), CACHED, "Kept by Windows for speed"));
                rest.push(("Free", s.ram_free as f64, 0, "Ready for your game"));
                match reserved_ram(s.ram_installed, s.ram_total) {
                    Some(r) => {
                        rest.push(("Reserved by hardware", r as f64, RESERVED, "Mostly built-in graphics. Windows can't use it"));
                        let text = format!("{} used of {} ({} usable)", bytes(used as u64), size(s.ram_installed), bytes(s.ram_total));
                        (s.ram_installed as f64, text)
                    }
                    None => (s.ram_total as f64, format!("{} used of {}", bytes(used as u64), size(s.ram_installed))),
                }
            }
            Metric::Vram => {
                let (used, all) = (s.vram_used as f64, s.vram_total.max(s.vram_used) as f64);
                rest.push(("Graphics driver", (used - owned).max(0.0), SYSTEM, "No program can free this"));
                rest.push(("Free", all - used, 0, "Ready for your game"));
                let h = if s.gpu_ok { format!("{} used of {}", bytes(s.vram_used), bytes(all as u64)) } else { "Not reported by this PC's graphics driver".into() };
                (all, h)
            }
        };
        rest.retain(|r| r.1 > 0.001 * total);
        let scale = total.max(owned + rest.iter().map(|r| r.1).sum::<f64>()).max(1e-9);
        c.text(rect(page.x, 108.0, page.w, 30.0), &head, Font::Number, TEXT, Align::Left);

        let bar = rect(page.x, 146.0, page.w, 22.0);
        c.round(bar, 6.0, RAISED);
        let pieces: Vec<(&str, f64, u32)> = kinds.iter().enumerate().map(|(i, k)| (k.0, k.2, kind_color(i))).chain(rest.iter().map(|r| (r.0, r.1, r.2))).collect();
        let mut x = bar.x;
        for (_, v, color) in &pieces {
            let w = (v / scale) as f32 * bar.w;
            if *color != 0 && w >= 1.0 {
                c.fill(rect(x, bar.y, (w - 1.0).max(1.0), bar.h), *color); // a hairline between neighbours
            }
            x += w;
        }

        // What's what.
        let across = ((page.w / 215.0) as usize).max(2);
        let w = page.w / across as f32;
        for (i, (label, v, color)) in pieces.iter().enumerate() {
            let (x, y) = (page.x + (i % across) as f32 * w, 180.0 + (i / across) as f32 * 22.0);
            dot(c, x, y + 6.0, *color);
            let lw = c.width(label, Font::Small).min(w - 88.0);
            c.text(rect(x + 16.0, y, lw, 20.0), label, Font::Small, TEXT, Align::Left);
            c.text(rect(x + 22.0 + lw, y, 66.0, 20.0), &show(*v), Font::Small, MUTED, Align::Left);
        }

        // Kind by kind, program by program.
        let top = 180.0 + pieces.len().div_ceil(across) as f32 * 22.0 + 12.0;
        c.fill(rect(page.x, top, page.w, 1.0), LINE);
        const MOST: usize = 8;
        let height: f32 = kinds.iter().map(|k| 38.0 + k.1.len().min(MOST + 1) as f32 * 28.0).sum::<f32>() + rest.len() as f32 * 38.0 + 16.0;
        let area = rect(page.x, top + 1.0, page.w, page.h - top - 1.0);
        let mut y = area.y - self.begin_scroll(c, area, height);
        let (value, share) = (page.right() - 170.0, page.right() - 80.0);
        let line = |c: &mut Canvas, y: f32, h: f32, x: f32, name: &str, note: &str, v: f64, f: Font, color: u32| {
            if y + h < area.y || y > area.bottom() {
                return;
            }
            let nw = c.width(name, f).min(page.w * 0.5);
            c.text(rect(x, y, nw + 2.0, h), name, f, color, Align::Left);
            c.text(rect(x + nw + 14.0, y, (value - x - nw - 20.0).max(0.0), h), note, Font::Small, 0x7E89A0, Align::Left);
            c.text(rect(value, y, 84.0, h), &show(v), f, if f == Font::Strong { TEXT } else { MUTED }, Align::Right);
            c.text(rect(share, y, 80.0, h), &percent(v / scale * 100.0), f, if f == Font::Strong { TEXT } else { MUTED }, Align::Right);
        };
        for (i, (kind, mut items, sum)) in kinds.into_iter().enumerate() {
            c.round(rect(page.x, y + 16.0, 9.0, 9.0), 3.0, kind_color(i));
            line(c, y + 3.0, 35.0, page.x + 18.0, kind, "", sum, Font::Strong, TEXT);
            y += 38.0;
            items.sort_by(|a, b| val(b).total_cmp(&val(a)));
            for r in items.iter().take(MOST) {
                let n = if r.count > 1 { format!("{} \u{D7}{}", shown_name(r), r.count) } else { shown_name(r).to_string() };
                line(c, y, 28.0, page.x + 18.0, &n, doing(r).0, val(r), Font::Body, 0xC4CCDB);
                y += 28.0;
            }
            if items.len() > MOST {
                let more = &items[MOST..];
                line(c, y, 28.0, page.x + 18.0, &format!("{} smaller ones", more.len()), "", more.iter().map(|r| val(r)).sum(), Font::Body, MUTED);
                y += 28.0;
            }
        }
        for (name, v, color, why) in rest {
            dot(c, page.x, y + 16.0, color);
            line(c, y + 3.0, 35.0, page.x + 18.0, name, why, v, Font::Strong, TEXT);
            y += 38.0;
        }
        c.unclip();
        self.snap = Some(s);
    }

    // -------------------------------------------------------------- your lists

    fn lists(&mut self, c: &mut Canvas, page: Rect) {
        self.title(c, page, "Your lists");
        let l = self.list;
        let tabs = LISTS.map(|(k, name, _)| {
            let n = self.cfg.list(k).len();
            (if n > 0 { format!("{name}  {n}") } else { name.to_string() }, Act::ShowList(k), k == l)
        });
        self.choices(c, page.x, 64.0, &tabs, Role::Tab);
        let about = LISTS.iter().find(|x| x.0 == l).unwrap().2;
        c.text(rect(page.x, 108.0, page.w, 22.0), about, Font::Body, MUTED, Align::Left);

        let field = rect(page.x, 142.0, (page.w - 90.0).min(420.0), 34.0);
        c.round(field, 8.0, PANEL);
        c.outline(field, 8.0, 1.0, 0x36415C);
        self.edit_at = Some(field.inset(10.0, 8.0));
        let w = c.width("Add", Font::Strong) + 32.0;
        self.button(c, field.right() + 8.0 + w, 142.0, "Add", Act::AddToList, true);

        let items = self.cfg.list(l).clone();
        let area = rect(page.x, 192.0, page.w, page.h - 192.0 - 12.0);
        if items.is_empty() {
            c.paragraph(rect(page.x, 200.0, page.w, 60.0),
                "Nothing here yet. Type a program's file name above, like discord.exe, or click it on the Home page.", Font::Body, 0x7E89A0);
            return;
        }
        let at = self.begin_scroll(c, area, items.len() as f32 * 40.0);
        for (i, exe) in items.iter().enumerate() {
            let y = area.y + i as f32 * 40.0 - at;
            c.text(rect(page.x, y, page.w - 110.0, 40.0), exe, Font::Body, TEXT, Align::Left);
            let act = Act::RemoveFromList(exe.clone());
            let b = rect(page.right() - 64.0, y + 10.0, 60.0, 20.0);
            c.text(b, "Remove", Font::Small, if self.hot(&act) { RED } else { MUTED }, Align::Right);
            self.ring(c, b, 3.0, &act);
            self.spot(c, b, act, format!("Remove {exe}"), Role::Button, false);
            c.fill(rect(page.x, y + 39.0, page.w, 1.0), LINE);
        }
        c.unclip();
    }

    // -------------------------------------------------------------- settings

    fn settings(&mut self, c: &mut Canvas, page: Rect) {
        self.title(c, page, "Settings");
        let area = rect(page.x, 62.0, page.w, page.h - 62.0);
        let tall = |i: &Item| match i {
            Item::Section(_) => 52.0,
            Item::Toggle(_, d, _) | Item::Choice(_, d, ..) | Item::Number(_, d, ..) => if d.is_empty() { 46.0 } else { 58.0 },
        };
        let mut y = area.y - self.begin_scroll(c, area, ITEMS.iter().map(tall).sum::<f32>() + 24.0);
        let mut cfg = self.cfg.clone();
        for (i, item) in ITEMS.iter().enumerate() {
            let h = tall(item);
            if y + h < area.y || y > area.bottom() {
                y += h;
                continue;
            }
            let line = rect(page.x, y, page.w, h);
            let (title, about, room) = match item {
                Item::Section(s) => {
                    c.text(rect(page.x, y + 18.0, page.w, 28.0), s, Font::Number, TEXT, Align::Left);
                    y += h;
                    continue;
                }
                Item::Toggle(t, d, get) => {
                    let (on, act) = (*get(&mut cfg), Act::Toggle(i));
                    self.switch(c, line.right() - 40.0, y + h / 2.0 - 10.0, on, &act);
                    self.spot(c, line, act, *t, Role::Switch, on);
                    (*t, *d, 60.0)
                }
                Item::Choice(t, d, options, get, _) => {
                    let on = get(&cfg);
                    let w: f32 = options.iter().map(|o| c.width(o, Font::Strong) + 24.0).sum::<f32>() + 6.0;
                    let items: Vec<_> = options.iter().enumerate().map(|(k, o)| (o.to_string(), Act::Choose(i, k), k == on)).collect();
                    self.choices(c, line.right() - w - 4.0, y + h / 2.0 - 16.0, &items, Role::Radio);
                    (*t, *d, w + 20.0)
                }
                Item::Number(t, d, unit, low, high, step, get) => {
                    let v = *get(&mut cfg);
                    let by = y + h / 2.0 - 14.0;
                    for (x, sign, d, ok, say) in [(116.0, "\u{2212}", -step, v > *low, "less"), (32.0, "+", *step, v < *high, "more")] {
                        let act = Act::Nudge(i, d);
                        let b = rect(line.right() - x, by, 28.0, 28.0);
                        c.round(b, 7.0, if self.hot(&act) && ok { HOVER } else { RAISED });
                        c.text(b, sign, Font::Strong, if ok { TEXT } else { STAYS }, Align::Center);
                        self.ring(c, b, 7.0, &act);
                        self.spot(c, b, act, format!("{t}: {say}, now {v} {unit}"), Role::Button, false);
                    }
                    c.text(rect(line.right() - 88.0, by, 56.0, 28.0), &format!("{v} {unit}"), Font::Strong, TEXT, Align::Center);
                    (*t, *d, 136.0)
                }
            };
            let w = page.w - room;
            if about.is_empty() {
                c.text(rect(page.x, y, w, h), title, Font::Body, TEXT, Align::Left);
            } else {
                c.text(rect(page.x, y + 9.0, w, 21.0), title, Font::Body, TEXT, Align::Left);
                c.text(rect(page.x, y + 29.0, w, 19.0), about, Font::Small, 0x7E89A0, Align::Left);
            }
            c.fill(rect(page.x, y + h - 1.0, page.w, 1.0), 0x161C2A);
            y += h;
        }
        c.unclip();
    }

    // -------------------------------------------------------------- activity

    fn activity(&mut self, c: &mut Canvas, page: Rect) {
        self.title(c, page, "Activity");
        let x = self.button(c, page.right(), PAD - 4.0, "Log folder", Act::OpenLogs, false);
        self.button(c, x - 8.0, PAD - 4.0, "Settings folder", Act::OpenConfig, false);
        let area = rect(page.x, 72.0, page.w, page.h - 84.0);
        let lines = std::mem::take(&mut self.log);
        let at = self.begin_scroll(c, area, lines.len() as f32 * 26.0);
        for (i, l) in lines.iter().rev().enumerate() {
            let y = area.y + i as f32 * 26.0 - at;
            if y + 26.0 < area.y || y > area.bottom() {
                continue;
            }
            let (time, what) = l.split_once("  ").unwrap_or(("", l));
            c.text(rect(page.x, y, 70.0, 26.0), time, Font::Small, 0x77819A, Align::Left);
            c.text(rect(page.x + 72.0, y, page.w - 72.0, 26.0), what, Font::Body, 0xC4CCDB, Align::Left);
        }
        c.unclip();
        self.log = lines;
    }
}

pub const LISTS: [(List, &str, &str); 5] = [
    (List::Games, "Games", "Always count as a game, the moment they start."),
    (List::NeverGames, "Never games", "Never start a boost, whatever they look like."),
    (List::Keep, "Always keep", "Stay open while you play."),
    (List::Close, "Always close", "Close when a game starts, forced if they refuse. Antivirus and anti-cheat always stay."),
    (List::Pause, "Always pause", "Freeze when a game starts, and carry on after."),
];

const COLUMNS: [(Column, &str); 7] = [
    (Column::Name, "App"),
    (Column::Kind, "What it is"),
    (Column::Action, "When a game starts"),
    (Column::Ram, "RAM"),
    (Column::Vram, "VRAM"),
    (Column::Cpu, "CPU"),
    (Column::Gpu, "GPU"),
];

/// The mark next to a name that says which part of the bar it is. No color: the empty part.
fn dot(c: &mut Canvas, x: f32, y: f32, color: u32) {
    let r = rect(x, y, 9.0, 9.0);
    if color == 0 { c.outline(r, 3.0, 1.0, STAYS) } else { c.round(r, 3.0, color) }
}

/// Where each column starts and how wide it is.
fn columns(x: f32, w: f32) -> [(f32, f32); 7] {
    let numbers = 72.0;
    let rest = w - 4.0 * numbers - 6.0 - 34.0; // the X at the end
    let widths = [rest * 0.42, rest * 0.27, rest * 0.31, numbers, numbers, numbers, numbers];
    let mut at = x + 6.0;
    widths.map(|w| {
        let r = (at, w - 6.0);
        at += w;
        r
    })
}

/// What happens to a program, in a word, and its color.
fn doing(r: &Row) -> (&'static str, u32) {
    if r.paused {
        return ("Paused", AMBER);
    }
    match r.action {
        _ if r.category == Category::Game => ("Gets the boost", VIOLET),
        Action::Close => ("Closes", CYAN),
        Action::Suspend => ("Pauses", AMBER),
        Action::Keep => ("Stays", MUTED),
    }
}

/// One of the four big numbers on Home.
struct Reading {
    value: String,
    about: String,
    gain: String,
    /// In use, total, and how much of it a game gets back. None: show the last two minutes instead.
    bar: Option<(u64, u64, u64)>,
    /// How much of the total nobody can use.
    taken: u64,
}

/// What stays in use, what your game gets back, what's free already.
fn memory_bar(c: &mut Canvas, bar: Rect, (used, total, back): (u64, u64, u64), behind: u32) {
    let r = bar.h / 2.0;
    c.round(bar, r, 0x2A344B);
    if used == 0 {
        return;
    }
    let px = |v: u64| (v as f64 / total.max(1) as f64) as f32 * bar.w;
    let (all, stays) = (px(used).max(bar.h), px(used - back));
    let whole = rect(bar.x, bar.y, all, bar.h);
    if stays >= all - 1.0 {
        c.round(whole, r, 0x6A7899);
        return;
    }
    c.round(whole, r, CYAN);
    c.clip(rect(bar.x, bar.y, (stays - 1.0).max(0.0), bar.h));
    c.round(whole, r, 0x6A7899);
    c.unclip();
    c.fill(rect(bar.x + stays - 1.0, bar.y, 2.0, bar.h), behind);
}

/// PureFrame's own file name has a version in it, which says nothing here.
fn shown_name(r: &Row) -> &str {
    if r.category == Category::Own { "PureFrame" } else { trim_exe(&r.name) }
}

pub fn trim_exe(n: &str) -> &str {
    if n.len() > 4 && n.is_char_boundary(n.len() - 4) && n[n.len() - 4..].eq_ignore_ascii_case(".exe") { &n[..n.len() - 4] } else { n }
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn short_gpu(name: &str) -> String {
    let s = name.replace("(TM)", "").replace("(R)", "");
    let s = ["NVIDIA GeForce ", "NVIDIA ", "AMD Radeon ", "AMD ", "Intel "].iter().find_map(|p| s.strip_prefix(p)).unwrap_or(&s);
    s.replace(" Laptop GPU", "").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_shortened() {
        assert_eq!((trim_exe("Game.EXE"), trim_exe("vmmem"), trim_exe(".exe")), ("Game", "vmmem", ".exe"));
        assert_eq!(short_gpu("NVIDIA GeForce RTX 4060 Laptop GPU"), "RTX 4060");
        assert_eq!(short_gpu("AMD Radeon(TM) RX 6600"), "RX 6600");
    }
}
