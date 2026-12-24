//! Only one PureFrame at a time. Opening it again shows the running one; opening a newer version replaces it.

use super::scan::pid_of;
use super::{control, wide, Handle};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// The invisible window every running copy has. Other copies talk to it.
pub const CONTROL_CLASS: &str = "PureFrame.Control";
pub const MSG_VERSION: u32 = WM_APP + 10;
pub const MSG_SHOW: u32 = WM_APP + 11;
pub const MSG_QUIT: u32 = WM_APP + 12;

/// The test on GitHub builds one that says it's old, to see it update itself.
pub const VERSION: &str = match option_env!("PUREFRAME_PRETEND_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// 2.0.1 as one number that compares the right way round.
pub fn version_number(v: &str) -> u32 {
    v.split('.').take(3).fold(0, |n, p| n << 8 | p.parse::<u32>().unwrap_or(0))
}

/// Held for as long as this copy runs. The name is the same as in version 1, so the two never run side by side.
pub struct Lock(#[allow(dead_code)] Handle);

pub fn lock(wait: Duration) -> Option<Lock> {
    let end = Instant::now() + wait;
    loop {
        // Fails when a copy running as admin owns it and this one doesn't: then it's simply taken.
        if let Some(h) = Handle::new(unsafe { CreateMutexW(std::ptr::null(), 0, wide(r"Local\PureFrame.SingleInstance").as_ptr()) }) {
            let r = unsafe { WaitForSingleObject(h.0, 0) };
            if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED {
                return Some(Lock(h));
            }
        }
        if Instant::now() >= end {
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub enum Running {
    /// The same version or a newer one was asked to show itself.
    Shown,
    /// An older version is closing to make room.
    Leaving,
    /// Something holds the lock, but it can't be reached.
    Unreachable,
}

/// Talks to the copy that's already running.
pub fn hand_over(show: bool) -> Running {
    unsafe {
        let find = || FindWindowW(wide(CONTROL_CLASS).as_ptr(), std::ptr::null());
        let mut hwnd = find();
        for _ in 0..20 {
            // It may have been opened a blink ago and not have its window yet.
            if !hwnd.is_null() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
            hwnd = find();
        }
        if hwnd.is_null() {
            return if end_version_1() { Running::Leaving } else { Running::Unreachable };
        }
        let mut theirs = 0;
        SendMessageTimeoutW(hwnd, MSG_VERSION, 0, 0, SMTO_ABORTIFHUNG, 3000, &mut theirs);
        if theirs != 0 && (theirs as u32) < version_number(VERSION) {
            PostMessageW(hwnd, MSG_QUIT, 0, 0);
            return Running::Leaving;
        }
        if show {
            AllowSetForegroundWindow(pid_of(hwnd as HWND));
            PostMessageW(hwnd, MSG_SHOW, 0, 0);
        }
        Running::Shown
    }
}

/// Version 1 can't be asked to leave, so it's ended. If a boost was on, its session file is still there, and this
/// version puts everything back from it.
fn end_version_1() -> bool {
    let procs = super::scan::Scanner::default().scan(&Default::default(), &mut false);
    let me = std::process::id();
    let session = procs.iter().find(|p| p.pid == me).map(|p| p.session);
    let old = procs.iter().filter(|p| p.pid != me && Some(p.session) == session && p.lower().starts_with("pureframe") && p.lower().ends_with(".exe"));
    let ended: Vec<bool> = old.map(|p| control::terminate(p.key())).collect();
    ended.contains(&true)
}

#[cfg(test)]
mod tests {
    #[test]
    fn versions_compare() {
        assert!(super::version_number("2.0.1") > super::version_number("2.0.0"));
        assert!(super::version_number("2.0.0") > super::version_number("1.12.9"));
    }
}
