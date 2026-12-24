//! Ties it together: the tray icon, the hotkey, the window (made when you open it, gone when you close it) and the
//! engine behind them.

use crate::core::config::List;
use crate::core::update::Update;
use crate::core::{Category, Config};
use crate::engine::{save_config, Command, Engine, Event};
use crate::log;
use crate::ui::access::{self, Access, MSG_PRESS};
use crate::ui::canvas::Canvas;
use crate::ui::color;
use crate::ui::settings::{Item, ITEMS};
use crate::ui::view::{trim_exe, Act, Page, View};
use crate::win::instance::{version_number, CONTROL_CLASS, MSG_QUIT, MSG_SHOW, MSG_VERSION, VERSION};
use crate::win::{control, log as log_file, now_filetime, optional_fn, startup, update, wide, CONFIG_DIR, CONFIG_FILE, DATA_DIR, OWN_EXE};
use std::cell::RefCell;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{EM_SETCUEBANNER, WM_MOUSELEAVE};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const MSG_ENGINE: u32 = WM_APP + 1;
const MSG_TRAY: u32 = WM_APP + 2;
const MSG_ADD: u32 = WM_APP + 3;
const HOTKEY: i32 = 1;
const TRAY_TIMER: usize = 1;
const WINDOW_CLASS: &str = "PureFrame.Window";
const APP_ICON: u16 = 1;

/// Things that make Windows call back into the app while they run (menus, dialogs), so they wait until the app isn't
/// in the middle of something.
enum Later {
    TrayMenu,
    RowMenu(String),
    RestartAsAdmin,
    /// The new version is downloaded: swap it in and start it.
    TakeOver(String),
    Quit,
    CloseWindow(HWND),
    Say(String),
    Speak(accesskit_windows::QueuedEvents),
    Answer(Box<dyn FnOnce() -> isize>),
}

struct App {
    engine: Engine,
    news: Arc<Mutex<Vec<Event>>>,
    cfg: Config,
    /// The invisible window that owns the tray icon and hotkey.
    control: HWND,
    main: Option<Main>,
    boosting: Option<String>,
    auto_start: bool,
    note: bool,
    update: Update,
    /// When GitHub was last asked, so the daily look isn't more often than that.
    update_asked: Option<Instant>,
    tray_ok: bool,
    taskbar_created: u32,
    hint_shown: bool,
    /// What the engine was last told about the window.
    visible: bool,
}

/// The window you see.
struct Main {
    hwnd: HWND,
    view: View,
    canvas: Option<Canvas>,
    access: Access,
    edit: HWND,
    edit_font: HFONT,
    edit_brush: HBRUSH,
    edit_shown: bool,
    drag_from: f32,
}

impl Drop for Main {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.edit_font);
            DeleteObject(self.edit_brush);
        }
    }
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

/// Runs until you exit. `hidden`: started by Windows. `show`: open the window whatever the settings say. `by_hand`: you
/// opened it, so games that are already running are left alone.
pub fn run(hidden: bool, show: bool, by_hand: bool) {
    dark_menus();
    let mut cfg = Config::load(&CONFIG_FILE);
    if !hidden {
        startup::follow_this_exe(); // opened by hand: this is the copy you want from now on
    }
    update::clean_up();
    // Opening it never switches this on. The window asks once.
    let note = !hidden && !cfg.asked_auto_start && !startup::running_from_temp() && !startup::is_on();
    cfg.asked_auto_start |= startup::is_on();
    save_config(&cfg);

    let control = unsafe {
        register(CONTROL_CLASS, control_proc);
        register(WINDOW_CLASS, window_proc);
        let (class, inst) = (wide(CONTROL_CLASS), GetModuleHandleW(std::ptr::null()));
        CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), class.as_ptr(), WS_POPUP, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null())
    };
    let news: Arc<Mutex<Vec<Event>>> = Default::default();
    let (inbox, to) = (news.clone(), control as usize);
    let engine = Engine::start(cfg.clone(), by_hand.then(now_filetime), move |e| {
        inbox.lock().unwrap().push(e);
        unsafe { PostMessageW(to as HWND, MSG_ENGINE, 0, 0) };
    });
    let open = show || (!hidden && (!cfg.start_minimized || note));
    let taskbar_created = unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) };
    // Copies without admin rights may still talk to one that has them, for these harmless messages only.
    for m in [MSG_VERSION, MSG_SHOW, MSG_QUIT, taskbar_created] {
        unsafe { ChangeWindowMessageFilterEx(control, m, MSGFLT_ALLOW, std::ptr::null_mut()) };
    }
    let mut app = App {
        engine,
        news,
        control,
        main: None,
        boosting: None,
        auto_start: startup::is_on(),
        note,
        update: Update::Idle,
        update_asked: None,
        tray_ok: false,
        taskbar_created,
        hint_shown: false,
        visible: false,
        cfg,
    };
    app.add_tray_icon();
    let keys = MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT;
    if unsafe { RegisterHotKey(control, HOTKEY, keys, b'B' as u32) } == 0 {
        log!("The hotkey Ctrl+Alt+Shift+B is taken by another app, so it's off.");
    }
    if open {
        app.open();
    } else {
        control::trim_self();
    }
    APP.set(Some(app));

    unsafe {
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
            if m.message == WM_KEYDOWN && in_edit_box(&m) {
                continue;
            }
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    APP.set(None);
}

/// Enter adds what's in the text box, Tab leaves it.
fn in_edit_box(m: &MSG) -> bool {
    let (key, parent) = (m.wParam as u16, unsafe { GetParent(m.hwnd) });
    let ours = APP.with_borrow(|a| a.as_ref().and_then(|a| a.main.as_ref()).is_some_and(|w| w.edit == m.hwnd));
    if ours && key == VK_RETURN {
        unsafe { PostMessageW(parent, MSG_ADD, 0, 0) };
    } else if ours && key == VK_TAB {
        unsafe { SetFocus(parent) };
    } else {
        return false;
    }
    true
}

unsafe fn register(class: &str, proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT) {
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let name = wide(class);
        let mut c: WNDCLASSEXW = std::mem::zeroed();
        c.cbSize = size_of::<WNDCLASSEXW>() as u32;
        c.lpfnWndProc = Some(proc);
        c.hInstance = inst;
        c.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
        c.hIcon = LoadIconW(inst, APP_ICON as usize as *const u16);
        c.lpszClassName = name.as_ptr();
        RegisterClassExW(&c);
    }
}

/// Menus follow Windows' dark mode only if asked, through a function without a name (used by Explorer itself).
fn dark_menus() {
    unsafe {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
        if optional_fn("dwmapi.dll", c"DwmSetWindowAttribute").is_none() {
            return;
        }
        let ux = LoadLibraryExW(wide("uxtheme.dll").as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if !ux.is_null()
            && let Some(f) = GetProcAddress(ux, 135 as *const u8)
        {
            const FORCE_DARK: i32 = 2;
            std::mem::transmute::<unsafe extern "system" fn() -> isize, extern "system" fn(i32) -> i32>(f)(FORCE_DARK);
        }
    }
}

fn set_text(to: &mut [u16], s: &str) {
    let w: Vec<u16> = s.encode_utf16().take(to.len() - 1).chain([0]).collect();
    to[..w.len()].copy_from_slice(&w);
}

fn open_folder(dir: &std::path::Path) {
    let _ = std::fs::create_dir_all(dir);
    control::run("explorer.exe", &format!("\"{}\"", dir.display()));
}

// ------------------------------------------------------------------ messages

/// Hands a message to the app. None: nothing to say, let Windows do what it usually does.
fn dispatch(f: impl FnOnce(&mut App, &mut Vec<Later>) -> Option<LRESULT>) -> Option<LRESULT> {
    let mut later = vec![];
    // Windows sometimes calls back in the middle of something; those messages get the usual treatment.
    let mut r = APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| f(a.as_mut()?, &mut later)));
    for l in later {
        match l {
            Later::TrayMenu => tray_menu(),
            Later::RowMenu(name) => row_menu(&name),
            Later::RestartAsAdmin => restart_as_admin(),
            Later::Quit => quit(),
            Later::CloseWindow(h) => unsafe {
                DestroyWindow(h);
            },
            Later::Say(text) => message_box(&text),
            Later::TakeOver(new) => take_over(&new),
            Later::Speak(e) => e.raise(),
            Later::Answer(f) => r = Some(f()),
        }
    }
    r
}

unsafe extern "system" fn control_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let r = dispatch(|a, later| a.control_message(msg, w, l, later));
    r.unwrap_or_else(|| unsafe { DefWindowProcW(h, msg, w, l) })
}

unsafe extern "system" fn window_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let r = dispatch(|a, later| a.window_message(h, msg, w, l, later));
    r.unwrap_or_else(|| unsafe { DefWindowProcW(h, msg, w, l) })
}

pub fn message_box(text: &str) {
    let owner = APP.with(|a| a.try_borrow().ok().and_then(|a| a.as_ref()?.main.as_ref().map(|m| m.hwnd))).unwrap_or_default();
    unsafe { MessageBoxW(owner, wide(text).as_ptr(), wide("PureFrame").as_ptr(), MB_ICONINFORMATION | MB_SETFOREGROUND) };
}

/// Shows a menu at the mouse. Returns the number of what was picked, or 0.
fn popup(owner: HWND, build: impl FnOnce(&dyn Fn(usize, &str, u32))) -> usize {
    unsafe {
        let m = CreatePopupMenu();
        build(&|id, text, flags| {
            let kind = if text.is_empty() { MF_SEPARATOR } else { MF_STRING };
            AppendMenuW(m, kind | flags, id, wide(text).as_ptr());
        });
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        SetForegroundWindow(owner); // or the menu wouldn't close when you click somewhere else
        let r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, owner, std::ptr::null());
        PostMessageW(owner, WM_NULL, 0, 0);
        DestroyMenu(m);
        r as usize
    }
}

fn tray_menu() {
    let Some((owner, boosting, auto)) = APP.with_borrow(|a| a.as_ref().map(|a| (a.control, a.boosting.clone(), a.auto_start))) else { return };
    let status = match boosting.as_deref() {
        None => "Watching for games".into(),
        Some("") => "Boost is on".into(),
        Some(g) => format!("Boosting {}", trim_exe(g)),
    };
    let on = |yes: bool| if yes { 0 } else { MF_GRAYED };
    let pick = popup(owner, |add| {
        add(9, &status, MF_GRAYED);
        add(0, "", 0);
        add(1, "Open PureFrame", MF_DEFAULT);
        add(2, "Boost now", on(boosting.is_none()));
        add(3, "Restore everything", on(boosting.is_some()));
        add(0, "", 0);
        add(4, "Settings", 0);
        add(5, "Start with Windows", if auto { MF_CHECKED } else { 0 });
        add(7, "Check for updates", 0);
        add(0, "", 0);
        add(6, "Exit", 0);
    });
    dispatch(|a, later| {
        match pick {
            1 => a.open(),
            2 => a.engine.send(Command::BoostNow),
            3 => a.engine.send(Command::Restore),
            4 => {
                a.open();
                a.go(Page::Settings);
            }
            5 => a.toggle_auto_start(later),
            6 => later.push(Later::Quit),
            7 => {
                a.open();
                a.look_for_update();
            }
            _ => {}
        }
        None
    });
}

fn row_menu(name: &str) {
    let info = APP.with_borrow(|a| {
        let a = a.as_ref()?;
        let m = a.main.as_ref()?;
        let r = m.view.snap.as_ref()?.rows.iter().find(|r| r.name == name)?;
        Some((m.hwnd, r.category, r.path.clone(), a.cfg.clone()))
    });
    let Some((owner, category, path, cfg)) = info else { return };
    if matches!(category, Category::Critical | Category::Own) {
        return;
    }
    let shown = trim_exe(name);
    let exe = Config::exe_name(name);
    let is = |l: List| cfg.list(l).contains(&exe);
    let locked = if category.is_locked() { MF_GRAYED } else { 0 };
    let tick = |yes: bool| if yes { MF_CHECKED } else { 0 };
    let pick = popup(owner, |add| {
        add(8, &format!("Close {shown} now"), locked);
        add(0, "", 0);
        add(9, "When a game starts:", MF_GRAYED);
        add(1, "Keep it open", locked | tick(is(List::Keep)));
        add(2, "Close it", locked | tick(is(List::Close)));
        add(3, "Pause it", locked | tick(is(List::Pause)));
        add(4, "Let PureFrame decide", locked | tick(!(is(List::Keep) || is(List::Close) || is(List::Pause))));
        add(0, "", 0);
        add(5, "This is a game", tick(is(List::Games)));
        add(6, "This is never a game", tick(is(List::NeverGames)));
        add(0, "", 0);
        add(7, "Show the file", if path.is_some() { 0 } else { MF_GRAYED });
    });
    let list = match pick {
        1 => List::Keep,
        2 => List::Close,
        3 => List::Pause,
        5 => List::Games,
        6 => List::NeverGames,
        7 => {
            control::run("explorer.exe", &format!("/select,\"{}\"", path.unwrap_or_default()));
            return;
        }
        8 => {
            dispatch(|a, later| {
                a.press(Act::Close(name.to_string()), later);
                None
            });
            return;
        }
        4 => {
            dispatch(|a, _| {
                a.change(|c| c.clear_rule(&exe));
                log!("{name} is back to the built-in rule.");
                None
            });
            return;
        }
        _ => return,
    };
    dispatch(|a, _| {
        // Picking what's already ticked takes it off again.
        if a.cfg.list(list).contains(&exe) { a.change(|c| c.remove(&exe, list)) } else { a.change(|c| c.add(&exe, list)) }
        None
    });
}

fn restart_as_admin() {
    // --wait: wait for this copy to close first. --show: open the window, so you can see it worked.
    let (verb, exe, args) = (wide("runas"), wide(&OWN_EXE), wide("--wait --show"));
    unsafe {
        let mut i: SHELLEXECUTEINFOW = std::mem::zeroed();
        i.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        i.fMask = SEE_MASK_NOASYNC;
        (i.lpVerb, i.lpFile, i.lpParameters, i.nShow) = (verb.as_ptr(), exe.as_ptr(), args.as_ptr(), SW_SHOWNORMAL);
        if ShellExecuteExW(&mut i) != 0 {
            log!("Restarting as admin...");
            quit();
        } else if GetLastError() == ERROR_CANCELLED {
            log!("Restart as admin was cancelled.");
        } else {
            message_box("PureFrame couldn't restart as admin. Exit it from the tray, then right-click the file and choose Run as administrator.");
        }
    }
}

fn take_over(new: &str) {
    if update::take_over(new) {
        log!("Restarting as the new version...");
        quit();
    } else {
        let _ = std::fs::remove_file(new);
        dispatch(|a, _| {
            a.set_update(Update::Failed("Windows didn't let PureFrame replace its own file. Download the new version by hand instead".into()));
            None
        });
    }
}

fn quit() {
    log!("PureFrame is closing.");
    APP.with(|a| {
        if let Ok(mut a) = a.try_borrow_mut()
            && let Some(a) = a.as_mut()
        {
            a.engine.send_and_wait(Command::Stop, Duration::from_secs(40));
            a.remove_tray_icon();
        }
    });
    unsafe { PostQuitMessage(0) };
}

// ------------------------------------------------------------------ the app

impl App {
    fn control_message(&mut self, msg: u32, w: WPARAM, l: LPARAM, later: &mut Vec<Later>) -> Option<LRESULT> {
        match msg {
            MSG_ENGINE => self.read_news(later),
            MSG_TRAY => match l as u32 {
                WM_LBUTTONUP => self.open(),
                WM_RBUTTONUP | WM_CONTEXTMENU => later.push(Later::TrayMenu),
                _ => {}
            },
            WM_HOTKEY => self.engine.send(Command::Hotkey),
            WM_TIMER if w == TRAY_TIMER => self.add_tray_icon(),
            MSG_VERSION => return Some(version_number(VERSION) as LRESULT),
            MSG_SHOW => self.open(),
            MSG_QUIT => {
                log!("A newer PureFrame was opened, making room for it.");
                later.push(Later::Quit);
            }
            WM_QUERYENDSESSION => {
                // Signing out or shutting down: paused apps must wake up so they can save and close.
                self.engine.send_and_wait(Command::WindowsIsClosing, Duration::from_secs(8));
                return Some(1);
            }
            m if m == self.taskbar_created => {
                self.tray_ok = false; // Explorer restarted and forgot every icon
                self.add_tray_icon();
            }
            _ => return None,
        }
        Some(0)
    }

    fn read_news(&mut self, later: &mut Vec<Later>) {
        let news = std::mem::take(&mut *self.news.lock().unwrap());
        for n in news {
            match n {
                Event::Notify(title, text) => self.notify(&title, &text),
                Event::Boost(b) => {
                    self.boosting = b;
                    self.add_tray_icon(); // new tooltip
                }
                Event::Update(Update::Ready(new)) if self.boosting.is_some() => {
                    // A game started during the download.
                    let _ = std::fs::remove_file(new);
                    self.set_update(Update::Failed("A game is running. Update after you close it".into()));
                }
                Event::Update(u) => {
                    if let Update::Ready(new) = &u {
                        later.push(Later::TakeOver(new.clone()));
                    }
                    self.set_update(u);
                }
                Event::CloseDone(name) => {
                    if let Some(m) = &mut self.main {
                        m.view.closing.retain(|n| *n != name);
                    }
                }
                Event::Snapshot(s) => {
                    if let Some(m) = &mut self.main {
                        m.view.update(s);
                    }
                }
            }
        }
        self.repaint();
    }

    fn repaint(&mut self) {
        if let Some(m) = &mut self.main {
            m.view.log = log_file::recent();
            unsafe { InvalidateRect(m.hwnd, std::ptr::null(), 0) };
        }
    }

    // -------------------------------------------------------------- tray

    fn tray_data(&self) -> NOTIFYICONDATAW {
        let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        (d.hWnd, d.uID) = (self.control, 1);
        d
    }

    fn add_tray_icon(&mut self) {
        let mut d = self.tray_data();
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        d.uCallbackMessage = MSG_TRAY;
        d.hIcon = icon(unsafe { GetSystemMetrics(SM_CXSMICON) });
        set_text(&mut d.szTip, &match self.boosting.as_deref() {
            None => "PureFrame: watching for games".to_string(),
            Some("") => "PureFrame: boost is on".into(),
            Some(g) => format!("PureFrame: boosting {}", trim_exe(g)),
        });
        unsafe {
            let how = if self.tray_ok { NIM_MODIFY } else { NIM_ADD };
            self.tray_ok = Shell_NotifyIconW(how, &d) != 0;
            // Right after signing in the taskbar may not be there yet: keep trying.
            if self.tray_ok { KillTimer(self.control, TRAY_TIMER) } else { SetTimer(self.control, TRAY_TIMER, 2000, None) as i32 };
        }
    }

    fn remove_tray_icon(&mut self) {
        unsafe { Shell_NotifyIconW(NIM_DELETE, &self.tray_data()) };
    }

    fn notify(&self, title: &str, text: &str) {
        let mut d = self.tray_data();
        d.uFlags = NIF_INFO;
        d.dwInfoFlags = NIIF_NONE | NIIF_RESPECT_QUIET_TIME;
        set_text(&mut d.szInfoTitle, title);
        set_text(&mut d.szInfo, text);
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
    }

    // -------------------------------------------------------------- the window

    fn open(&mut self) {
        if let Some(m) = &self.main {
            unsafe {
                if IsIconic(m.hwnd) != 0 {
                    ShowWindow(m.hwnd, SW_RESTORE);
                }
                SetForegroundWindow(m.hwnd);
            }
            return;
        }
        unsafe {
            let (class, inst, none) = (wide(WINDOW_CLASS), GetModuleHandleW(std::ptr::null()), std::ptr::null_mut());
            let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
            let hwnd = CreateWindowExW(0, class.as_ptr(), wide("PureFrame").as_ptr(), style, 0, 0, 100, 100, none, none, inst, std::ptr::null());
            if hwnd.is_null() {
                log!("Windows couldn't open the window (error {}).", GetLastError());
                return;
            }
            // Dark title bar in the sidebar's color (the color part needs Windows 11).
            for (what, v) in [(20u32, 1u32), (35, 0x1B120E)] {
                DwmSetWindowAttribute(hwnd, what, (&raw const v).cast(), 4);
            }
            // Centered on the screen, never bigger than it.
            let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
            let mut area: RECT = std::mem::zeroed();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0);
            let (sw, sh) = (area.right - area.left, area.bottom - area.top);
            let (w, h) = (((1120.0 * scale) as i32).min(sw), ((800.0 * scale) as i32).min(sh));
            SetWindowPos(hwnd, std::ptr::null_mut(), area.left + (sw - w) / 2, area.top + (sh - h) / 2, w, h, SWP_NOZORDER | SWP_NOACTIVATE);

            let edit = CreateWindowExW(
                0, wide("EDIT").as_ptr(), std::ptr::null(), WS_CHILD | ES_AUTOHSCROLL as u32, 0, 0, 10, 10, hwnd, std::ptr::null_mut(), inst, std::ptr::null(),
            );
            SendMessageW(edit, EM_SETCUEBANNER, 1, wide("File name, like discord.exe").as_ptr() as isize);
            let mut view = View::new(self.cfg.clone(), *control::ELEVATED, self.auto_start, icon((30.0 * scale) as i32));
            (view.note, view.log, view.update) = (self.note, log_file::recent(), self.update.clone());
            self.main = Some(Main {
                hwnd,
                view,
                canvas: None,
                access: Access::new(hwnd as usize),
                edit,
                edit_font: std::ptr::null_mut(),
                edit_brush: CreateSolidBrush(swap(color::PANEL)),
                edit_shown: false,
                drag_from: 0.0,
            });
            self.tell_visible(true);
            ShowWindow(hwnd, SW_SHOWNORMAL);
            SetForegroundWindow(hwnd);
        }
        if self.cfg.check_for_updates && self.update_asked.is_none_or(|t| t.elapsed() > Duration::from_secs(24 * 3600)) {
            self.look_for_update();
        }
    }

    fn set_update(&mut self, u: Update) {
        match &u {
            Update::Available(r) => log!("Version {} is out.", r.version),
            Update::Latest => log!("You have the latest version ({VERSION})."),
            Update::Failed(why) => log!("The update didn't work: {why}."),
            _ => {}
        }
        if let Some(m) = &mut self.main {
            m.view.update = u.clone();
        }
        self.update = u;
        self.repaint();
    }

    /// Does the slow part of an update next to everything else, and reports back like the engine does.
    fn in_background(&self, f: impl FnOnce(&dyn Fn(Update)) + Send + 'static) {
        let (inbox, to) = (self.news.clone(), self.control as usize);
        std::thread::spawn(move || {
            f(&|u| {
                inbox.lock().unwrap().push(Event::Update(u));
                unsafe { PostMessageW(to as HWND, MSG_ENGINE, 0, 0) };
            })
        });
    }

    fn look_for_update(&mut self) {
        if self.update.is_busy() {
            return;
        }
        self.update_asked = Some(Instant::now());
        self.set_update(Update::Checking);
        self.in_background(|tell| {
            tell(match update::check(VERSION) {
                Ok(Some(r)) => Update::Available(r),
                Ok(None) => Update::Latest,
                Err(why) => Update::Failed(why),
            })
        });
    }

    fn press_update(&mut self, later: &mut Vec<Later>) {
        let Update::Available(r) = self.update.clone() else { return self.look_for_update() };
        if self.boosting.is_some() {
            later.push(Later::Say("A game is being boosted. Update after you close it, so nothing changes while you play.".into()));
            return;
        }
        log!("Downloading version {}...", r.version);
        self.set_update(Update::Downloading(0));
        self.in_background(move |tell| {
            let mut last = 0;
            let done = update::download(&r, |now, total| {
                let p = (now * 100 / total.max(now).max(1)) as u8;
                if p >= last + 5 {
                    last = p;
                    tell(Update::Downloading(p));
                }
            });
            tell(match done {
                Ok(new) => Update::Ready(new),
                Err(why) => Update::Failed(why),
            })
        });
    }

    fn tell_visible(&mut self, v: bool) {
        if std::mem::replace(&mut self.visible, v) != v {
            self.engine.send(Command::Visible(v));
        }
    }

    fn go(&mut self, p: Page) {
        if let Some(m) = &mut self.main {
            m.view.page = p;
        }
        self.repaint();
    }

    /// Changes your settings, saves them and tells everyone.
    fn change(&mut self, f: impl FnOnce(&mut Config)) {
        f(&mut self.cfg);
        self.cfg.normalize();
        save_config(&self.cfg);
        self.engine.send(Command::SetConfig(Box::new(self.cfg.clone())));
        if let Some(m) = &mut self.main {
            m.view.cfg = self.cfg.clone();
        }
        self.repaint();
    }

    fn toggle_auto_start(&mut self, later: &mut Vec<Later>) {
        let on = !self.auto_start;
        let worked = startup::set(on);
        self.auto_start = startup::is_on();
        if worked {
            log!("{}", if on { "PureFrame will start by itself when you sign in to Windows." } else { "PureFrame won't start by itself anymore." });
        } else {
            later.push(Later::Say(String::from(if on {
                "Windows didn't let PureFrame turn this on."
            } else {
                "This was turned on as admin, so turning it off needs admin too. Click Restart as admin, then try again."
            })));
        }
        self.note = false;
        self.change(|c| c.asked_auto_start = true);
        if let Some(m) = &mut self.main {
            (m.view.auto_start, m.view.note) = (self.auto_start, false);
        }
        self.repaint();
    }

    fn press(&mut self, act: Act, later: &mut Vec<Later>) {
        match act {
            Act::Go(p) => self.go(p),
            Act::Boost => self.engine.send(Command::BoostNow),
            Act::Restore => self.engine.send(Command::Restore),
            Act::SkipReopening => self.engine.send(Command::SkipReopening),
            Act::AutoStart | Act::YesAutoStart => self.toggle_auto_start(later),
            Act::AutoBoost => self.change(|c| c.auto_boost ^= true),
            Act::Update => self.press_update(later),
            Act::Admin => later.push(Later::RestartAsAdmin),
            Act::Close(name) => {
                if let Some(m) = &mut self.main {
                    if m.view.closing.contains(&name) {
                        return;
                    }
                    m.view.closing.push(name.clone());
                }
                self.engine.send(Command::CloseNow(name));
            }
            Act::Rank(col) => {
                if let Some(m) = &mut self.main {
                    m.view.sort = (col, true);
                    m.view.scroll.insert(Page::Home, 0.0);
                }
            }
            Act::Rule(name) => later.push(Later::RowMenu(name)),
            Act::WindowsToo => self.change(|c| c.show_windows_processes ^= true),
            Act::OpenLogs => open_folder(&DATA_DIR),
            Act::OpenConfig => open_folder(&CONFIG_DIR),
            Act::AddToList => self.add_typed(),
            Act::RemoveFromList(exe) => {
                let Some(l) = self.main.as_ref().map(|m| m.view.list) else { return };
                self.change(|c| c.remove(&exe, l));
            }
            Act::Toggle(i) => {
                if let Item::Toggle(_, _, get) = ITEMS[i] {
                    self.change(|c| *get(c) ^= true);
                }
            }
            Act::Choose(i, k) => {
                if let Item::Choice(.., set) = ITEMS[i] {
                    self.change(|c| set(c, k));
                }
            }
            Act::Nudge(i, d) => {
                if let Item::Number(_, _, _, low, high, _, get) = ITEMS[i] {
                    self.change(|c| *get(c) = (*get(c) + d).clamp(low, high));
                }
            }
            Act::CloseNote => {
                self.note = false;
                self.change(|c| c.asked_auto_start = true);
                if let Some(m) = &mut self.main {
                    m.view.note = false;
                }
            }
            Act::Sort(col) => {
                if let Some(m) = &mut self.main {
                    let (now, down) = m.view.sort;
                    m.view.sort = (col, now != col || !down);
                }
            }
            Act::Measure(x) => {
                if let Some(m) = &mut self.main {
                    m.view.metric = x;
                }
            }
            Act::ShowList(l) => {
                if let Some(m) = &mut self.main {
                    m.view.list = l;
                }
            }
            Act::ScrollBar => {}
        }
        self.repaint();
    }

    fn add_typed(&mut self) {
        let Some(m) = &self.main else { return };
        let mut buf = [0u16; 260];
        unsafe { GetWindowTextW(m.edit, buf.as_mut_ptr(), buf.len() as i32) };
        let (typed, l) = (Config::exe_name(&crate::win::text(&buf)), m.view.list);
        if typed.is_empty() {
            unsafe { SetFocus(m.edit) };
            return;
        }
        unsafe { SetWindowTextW(m.edit, wide("").as_ptr()) };
        self.change(|c| c.add(&typed, l));
    }

    fn window_message(&mut self, h: HWND, msg: u32, w: WPARAM, l: LPARAM, later: &mut Vec<Later>) -> Option<LRESULT> {
        let m = self.main.as_mut().filter(|m| m.hwnd == h)?;
        let scale = unsafe { GetDpiForWindow(h) }.max(96) as f32 / 96.0;
        let (x, y) = ((l & 0xFFFF) as i16 as f32 / scale, (l >> 16 & 0xFFFF) as i16 as f32 / scale);
        let redraw = |h: HWND| unsafe { InvalidateRect(h, std::ptr::null(), 0) };
        match msg {
            WM_PAINT => {
                m.paint(scale, later);
                return Some(0);
            }
            WM_ERASEBKGND => return Some(1),
            WM_SIZE => {
                redraw(h);
                self.tell_visible(w as u32 != SIZE_MINIMIZED);
            }
            WM_GETMINMAXINFO => unsafe {
                let i = &mut *(l as *mut MINMAXINFO);
                i.ptMinTrackSize = POINT { x: (980.0 * scale) as i32, y: (600.0 * scale) as i32 };
            },
            WM_DPICHANGED => unsafe {
                let r = &*(l as *const RECT);
                SetWindowPos(h, std::ptr::null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                m.view.logo = icon((30.0 * (w & 0xFFFF) as f32 / 96.0) as i32);
                redraw(h);
            },
            WM_MOUSEMOVE => {
                if m.view.pressed == Some(Act::ScrollBar) {
                    m.view.drag_scroll(y - m.drag_from);
                    m.drag_from = y;
                    redraw(h);
                    return Some(0);
                }
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                unsafe { TrackMouseEvent(&mut t) };
                let over = m.view.at(x, y).map(|s| s.act.clone());
                if over != m.view.hover {
                    m.view.hover = over;
                    redraw(h);
                }
            }
            WM_MOUSELEAVE => {
                m.view.hover = None;
                redraw(h);
            }
            WM_SETCURSOR if l as u32 & 0xFFFF == HTCLIENT && w as HWND == h => {
                let hand = m.view.hover.as_ref().is_some_and(|a| *a != Act::ScrollBar) && m.view.hover_works();
                unsafe { SetCursor(LoadCursorW(std::ptr::null_mut(), if hand { IDC_HAND } else { IDC_ARROW })) };
                return Some(1);
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                m.view.focus = None;
                m.view.pressed = m.view.at(x, y).map(|s| s.act.clone());
                m.drag_from = y;
                unsafe {
                    SetFocus(h);
                    SetCapture(h);
                }
                redraw(h);
            }
            WM_LBUTTONUP => {
                unsafe { ReleaseCapture() };
                let down = m.view.pressed.take();
                let up = m.view.at(x, y).map(|s| s.act.clone());
                redraw(h);
                if let Some(a) = up.filter(|a| down.as_ref() == Some(a)) {
                    self.press(a, later);
                }
            }
            WM_RBUTTONUP => {
                if let Some(a @ Act::Rule(_)) = m.view.at(x, y).map(|s| s.act.clone()) {
                    self.press(a, later);
                }
            }
            WM_MOUSEWHEEL => {
                m.view.scroll_by(-((w >> 16) as i16 as f32) / 120.0 * 102.0);
                m.view.hover = None;
                redraw(h);
            }
            WM_KEYDOWN => {
                let page = m.view.page_height() * 0.9;
                match w as u16 {
                    VK_TAB => m.move_focus(unsafe { GetKeyState(VK_SHIFT as i32) } < 0),
                    VK_RETURN | VK_SPACE => {
                        if let Some(a) = m.view.focus.clone() {
                            self.press(a, later);
                        }
                    }
                    VK_ESCAPE => m.view.focus = None,
                    VK_DOWN => m.view.scroll_by(40.0),
                    VK_UP => m.view.scroll_by(-40.0),
                    VK_NEXT => m.view.scroll_by(page),
                    VK_PRIOR => m.view.scroll_by(-page),
                    VK_HOME => m.view.scroll_by(f32::MIN),
                    VK_END => m.view.scroll_by(f32::MAX),
                    _ => return None,
                }
                redraw(h);
            }
            MSG_ADD => self.add_typed(),
            MSG_PRESS => {
                let hit = m.view.spots.iter().find(|s| access::id(s) == w as u64).map(|s| s.act.clone());
                if let Some(a) = hit {
                    self.press(a, later);
                }
            }
            WM_CTLCOLOREDIT => unsafe {
                SetTextColor(w as HDC, swap(color::TEXT));
                SetBkColor(w as HDC, swap(color::PANEL));
                return Some(m.edit_brush as LRESULT);
            },
            WM_SETFOCUS | WM_KILLFOCUS => {
                later.extend(m.access.focused(msg == WM_SETFOCUS).map(Later::Speak));
            }
            WM_GETOBJECT => {
                let answer = m.access.answer(w, l, &m.view.spots, scale)?;
                later.push(Later::Answer(Box::new(answer)));
            }
            WM_CLOSE => {
                // The X closes the window and frees everything it used. PureFrame keeps watching from the tray.
                self.main = None;
                self.tell_visible(false);
                if !self.hint_shown && !self.auto_start_known() {
                    self.notify("PureFrame is still running", "It keeps watching for games from the tray. Right-click its icon to exit.");
                }
                self.hint_shown = true;
                later.push(Later::CloseWindow(h));
                return Some(0);
            }
            _ => return None,
        }
        Some(0)
    }

    /// Someone who has PureFrame start by itself knows it lives in the tray.
    fn auto_start_known(&self) -> bool {
        self.auto_start && !self.note
    }
}

impl Main {
    fn paint(&mut self, scale: f32, later: &mut Vec<Later>) {
        unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(self.hwnd, &mut ps);
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(self.hwnd, &mut r);
            if r.right > 0 && r.bottom > 0 {
                if !self.canvas.as_ref().is_some_and(|c| c.fits(r.right, r.bottom, scale)) {
                    if self.canvas.as_ref().is_none_or(|c| c.scale != scale) {
                        self.new_edit_font(scale);
                    }
                    self.canvas = None; // give the old one back first
                    self.canvas = Canvas::new(r.right, r.bottom, scale);
                }
                if let Some(c) = &mut self.canvas {
                    self.view.paint(c);
                    c.copy_to(dc);
                }
            }
            EndPaint(self.hwnd, &ps);
        }
        self.place_edit(scale);
        let focus = self.view.focus.as_ref().and_then(|f| self.view.spots.iter().find(|s| s.act == *f));
        later.extend(self.access.update(&self.view.spots, focus, scale).map(Later::Speak));
    }

    fn new_edit_font(&mut self, scale: f32) {
        unsafe {
            let (set, clear) = (DEFAULT_CHARSET as u32, CLEARTYPE_QUALITY as u32);
            let f = CreateFontW(-(13.5 * scale).round() as i32, 0, 0, 0, 400, 0, 0, 0, set, 0, 0, clear, 0, wide("Segoe UI").as_ptr());
            SendMessageW(self.edit, WM_SETFONT, f as usize, 1);
            DeleteObject(self.edit_font);
            self.edit_font = f;
        }
    }

    fn place_edit(&mut self, scale: f32) {
        unsafe {
            if let Some(e) = self.view.edit_at {
                let s = |v: f32| (v * scale).round() as i32;
                SetWindowPos(self.edit, std::ptr::null_mut(), s(e.x), s(e.y), s(e.w), s(e.h), SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            } else if self.edit_shown {
                ShowWindow(self.edit, SW_HIDE);
            }
            self.edit_shown = self.view.edit_at.is_some();
        }
    }

    fn move_focus(&mut self, back: bool) {
        let all: Vec<&Act> = self.view.spots.iter().filter(|s| !s.name.is_empty()).map(|s| &s.act).collect();
        if all.is_empty() {
            return;
        }
        let now = self.view.focus.as_ref().and_then(|f| all.iter().position(|a| *a == f));
        let next = match (now, back) {
            (None, false) => 0,
            (None, true) => all.len() - 1,
            (Some(i), false) => (i + 1) % all.len(),
            (Some(i), true) => (i + all.len() - 1) % all.len(),
        };
        self.view.focus = Some(all[next].clone());
    }
}

/// The app's icon at about this size.
fn icon(size: i32) -> HICON {
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        LoadImageW(inst, APP_ICON as usize as *const u16, IMAGE_ICON, size, size, LR_SHARED) as HICON
    }
}

/// 0xRRGGBB to the 0xBBGGRR Windows wants.
fn swap(c: u32) -> u32 {
    (c & 0xFF) << 16 | c & 0xFF00 | c >> 16
}
