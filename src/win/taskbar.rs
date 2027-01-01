//! Closing Explorer during a game: the taskbar, the desktop and any open folders. A second, tiny copy of PureFrame waits
//! next to it, so if PureFrame ever dies in the middle of a game, you still get your desktop back.

use super::control::{remember_user, run, run_as_self, terminate};
use super::scan::{pid_of, Scanner};
use super::{wide, Handle, OWN_EXE};
use crate::log;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, WAIT_TIMEOUT};
use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsWindowVisible, PostMessageW, SendMessageTimeoutW, SMTO_ABORTIFHUNG, SMTO_BLOCK, WM_NULL, WM_USER,
};

/// What the taskbar's own hidden "Exit Explorer" command sends. Explorer saves its settings and leaves, and Windows
/// doesn't start it again like it would after a crash.
const EXIT_EXPLORER: u32 = WM_USER + 436;

/// The Explorer that was asked to leave. It can take its time, and until it's gone its taskbar doesn't count.
static LEAVING: AtomicU32 = AtomicU32::new(0);

fn find(class: &str) -> HWND {
    unsafe { FindWindowW(wide(class).as_ptr(), std::ptr::null()) }
}

pub fn is_open() -> bool {
    !find("Shell_TrayWnd").is_null()
}

/// There, on the screen, and answering. Asked directly: Windows' own "is it hung" says no for a frozen Explorer.
fn works() -> bool {
    let bar = find("Shell_TrayWnd");
    let mut r = 0;
    !bar.is_null()
        && unsafe { IsWindowVisible(bar) != 0 && SendMessageTimeoutW(bar, WM_NULL, 0, 0, SMTO_ABORTIFHUNG | SMTO_BLOCK, 1000, &mut r) != 0 }
}

fn is_copying() -> bool {
    let w = find("OperationStatusWindow");
    !w.is_null() && unsafe { IsWindowVisible(w) } != 0
}

/// Whether a program ended within the time given.
fn ended(pid: u32, wait: Duration) -> bool {
    let h = Handle::new(unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) });
    h.is_none_or(|h| unsafe { WaitForSingleObject(h.0, wait.as_millis() as u32) } != WAIT_TIMEOUT)
}

/// Returns whether Explorer was asked to leave. From then on the taskbar has to be brought back, even if it's still
/// there right now: a slow Explorer can need longer than anyone wants to wait.
pub fn close() -> bool {
    let bar = find("Shell_TrayWnd");
    if bar.is_null() {
        return false;
    }
    if is_copying() {
        log!("The taskbar stays: Explorer is copying files, and closing it would stop that");
        return false;
    }
    let explorer = pid_of(bar);
    remember_user();
    if !run_as_self(&OWN_EXE, &format!("--guard {}", std::process::id())) {
        log!("The taskbar stays: couldn't start what brings it back in an emergency");
        return false;
    }
    std::thread::sleep(Duration::from_millis(500)); // the guard looks at Explorer before it's gone
    LEAVING.store(explorer, Ordering::Relaxed);
    unsafe { PostMessageW(bar, EXIT_EXPLORER, 0, 0) };
    ended(explorer, Duration::from_secs(6));
    log!("{}", if is_open() { "Asked the taskbar and desktop to close, they're taking their time" } else { "Closed the taskbar and desktop until the game ends" });
    true
}

/// Brings the taskbar back and makes sure it stays. Tries a few ways, because starting Explorer can fail or only open
/// a folder. Returns whether it's there.
pub fn open() -> bool {
    let leaving = LEAVING.swap(0, Ordering::Relaxed);
    // An Explorer that was there before this, but is on its way out or isn't working.
    let old = if is_open() && (owner() == leaving || !works()) { owner() } else { 0 };
    if old != 0 && old == leaving {
        ended(old, Duration::from_secs(5));
    } else if leaving != 0 && !is_open() {
        ended(leaving, Duration::from_secs(2)); // a short game: the old one may still be on its way out
    }
    let explorer = format!(r"{}\explorer.exe", std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into()));
    for attempt in 0..4 {
        // Nothing there on the first look: start it right away instead of waiting for it.
        if (attempt > 0 || is_open()) && settled(Duration::from_secs(if attempt == 0 { 1 } else { 10 })) {
            if attempt > 1 {
                log!("The taskbar is back after {attempt} tries");
            }
            return true;
        }
        if is_open() {
            // Stuck halfway through closing, it would keep a new one from starting forever. One that nobody asked to
            // leave gets longer: it may only just have been started.
            let stuck = old != 0 && owner() == old && (old == leaving || attempt >= 2);
            if !stuck || !replace(old) {
                continue; // it's starting, give it more time
            }
        }
        if attempt >= 2 && !is_copying() {
            end_leftovers();
        }
        // The last way is without the normal user's rights, in case those are the problem.
        if attempt < 3 { run(&explorer, "") } else { run_as_self(&explorer, "") };
    }
    settled(Duration::from_secs(10))
}

/// The Explorer the taskbar belongs to.
fn owner() -> u32 {
    pid_of(find("Shell_TrayWnd"))
}

/// Ends an Explorer that's stuck. Returns whether a new one has to be started: Windows sometimes does that by itself,
/// and a second one would only open a folder.
fn replace(stuck: u32) -> bool {
    if is_copying() || !terminate((stuck, 0)) {
        return false;
    }
    log!("The old taskbar was stuck while closing, so it was ended");
    ended(stuck, Duration::from_secs(2));
    let end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < end {
        if is_open() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

/// Waits until the taskbar works, and still does a moment later.
fn settled(at_most: Duration) -> bool {
    let end = Instant::now() + at_most;
    loop {
        if works() {
            std::thread::sleep(Duration::from_millis(700));
            if works() {
                return true;
            }
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Ends Explorers that run without a taskbar. While one is there, starting another may only hand over to it.
fn end_leftovers() {
    let procs = Scanner::default().scan(&Default::default(), &mut false);
    let session = procs.iter().find(|p| p.pid == std::process::id()).map(|p| p.session);
    for p in procs.iter().filter(|p| Some(p.session) == session && p.lower() == "explorer.exe") {
        terminate(p.key());
    }
}

/// The second copy: waits for the first one to end, however that happens.
pub fn guard(pid: u32) {
    remember_user();
    if let Some(h) = Handle::new(unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) }) {
        super::control::trim_self();
        let mut was_closed = false;
        let started = Instant::now();
        while unsafe { WaitForSingleObject(h.0, 2000) } == WAIT_TIMEOUT {
            was_closed |= !is_open();
            // It's back, or it never closed: nothing left to guard.
            if works() && (was_closed || started.elapsed() > Duration::from_secs(180)) {
                return;
            }
        }
    }
    std::thread::sleep(Duration::from_secs(1));
    if !works() {
        log!("PureFrame stopped in the middle of a game. Bringing the taskbar and desktop back.");
        open();
    }
}
