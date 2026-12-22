//! Closing Explorer during a game: the taskbar, the desktop and any open folders. A second, tiny copy of PureFrame waits
//! next to it, so if PureFrame ever dies in the middle of a game, you still get your desktop back.

use super::control::{remember_user, run, run_as_self};
use super::scan::pid_of;
use super::{wide, Handle, OWN_EXE};
use crate::log;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::WAIT_TIMEOUT;
use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, IsWindowVisible, PostMessageW, WM_USER};

/// What the taskbar's own hidden "Exit Explorer" command sends. Explorer saves its settings and leaves, and Windows
/// doesn't start it again like it would after a crash.
const EXIT_EXPLORER: u32 = WM_USER + 436;

fn find(class: &str) -> windows_sys::Win32::Foundation::HWND {
    unsafe { FindWindowW(wide(class).as_ptr(), std::ptr::null()) }
}

pub fn is_open() -> bool {
    !find("Shell_TrayWnd").is_null()
}

/// Returns whether it's closed now.
pub fn close() -> bool {
    let bar = find("Shell_TrayWnd");
    if bar.is_null() {
        return false;
    }
    let copying = find("OperationStatusWindow");
    if !copying.is_null() && unsafe { IsWindowVisible(copying) } != 0 {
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
    unsafe {
        let h = Handle::new(OpenProcess(PROCESS_SYNCHRONIZE, 0, explorer));
        PostMessageW(bar, EXIT_EXPLORER, 0, 0);
        match h {
            Some(h) => _ = WaitForSingleObject(h.0, 6000),
            None => std::thread::sleep(Duration::from_secs(2)),
        }
    }
    let closed = !is_open();
    log!("{}", if closed { "Closed the taskbar and desktop until the game ends" } else { "The taskbar didn't close, so it stays" });
    closed
}

/// Starts Explorer again if it isn't there, and waits for the taskbar.
pub fn open() -> bool {
    if is_open() {
        return true;
    }
    let started = run("explorer.exe", "");
    let end = Instant::now() + Duration::from_secs(15);
    while started && !is_open() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(200));
    }
    is_open()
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
            if is_open() && (was_closed || started.elapsed() > Duration::from_secs(20)) {
                return;
            }
        }
    }
    std::thread::sleep(Duration::from_secs(1));
    if !is_open() {
        log!("PureFrame stopped in the middle of a game. Bringing the taskbar and desktop back.");
        open();
    }
}
