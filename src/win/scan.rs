//! Lists running processes and windows.
//!
//! One Windows call returns every process with its parent, start time, CPU time and memory, so a check costs a few
//! milliseconds. A process is only opened once in its life, to learn where its exe is.

use super::{text, Handle};
use crate::core::{Exe, Foreground, Key, Proc};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT, STATUS_INFO_LENGTH_MISMATCH, UNICODE_STRING};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::BOOL;

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQuerySystemInformation(class: i32, buf: *mut u8, len: u32, needed: *mut u32) -> i32;
}
const SYSTEM_PROCESS_INFORMATION: i32 = 5;

/// What Windows fills in per process (the start of SYSTEM_PROCESS_INFORMATION).
#[repr(C)]
struct Raw {
    next: u32,
    threads: u32,
    private_working_set: i64,
    hard_faults: u32,
    peak_threads: u32,
    cycles: u64,
    created: i64,
    user: i64,
    kernel: i64,
    name: UNICODE_STRING,
    base_priority: i32,
    pid: usize,
    parent: usize,
    handles: u32,
    session: u32,
    page_dir: usize,
    peak_virtual: usize,
    virtual_size: usize,
    page_faults: u32,
    peak_working_set: usize,
    working_set: usize,
}

struct Known {
    exe: Arc<Exe>,
    accessible: bool,
    cpu: i64,
}

#[derive(Default)]
pub struct Scanner {
    buf: Vec<u64>,
    known: HashMap<Key, Known>,
    last: Option<Instant>,
}

impl Scanner {
    /// Every running process. `fresh` is set to true if a process started or ended since the last scan.
    pub fn scan(&mut self, windows: &HashSet<u32>, fresh: &mut bool) -> Vec<Proc> {
        if self.buf.is_empty() {
            self.buf = vec![0; 64 << 10];
        }
        loop {
            let mut needed = 0;
            let len = (self.buf.len() * 8) as u32;
            let r = unsafe { NtQuerySystemInformation(SYSTEM_PROCESS_INFORMATION, self.buf.as_mut_ptr().cast(), len, &mut needed) };
            if r == STATUS_INFO_LENGTH_MISMATCH {
                self.buf = vec![0; (needed as usize / 8).max(self.buf.len()) * 5 / 4];
                continue;
            }
            if r < 0 {
                return vec![];
            }
            break;
        }

        let now = Instant::now();
        let elapsed = self.last.replace(now).map_or(0.0, |l| (now - l).as_secs_f64()) * 1e7;
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let mut out = Vec::with_capacity(self.known.len() + 16);
        let mut seen = HashMap::with_capacity(self.known.len() + 16);
        let mut added = false;
        let mut at = self.buf.as_ptr().cast::<u8>();
        loop {
            // Safety: Windows wrote a chain of these into buf, each `next` bytes after the one before.
            let r = unsafe { &*at.cast::<Raw>() };
            let pid = r.pid as u32;
            let key = (pid, r.created);
            let cpu_time = r.user + r.kernel;
            let mut known = self.known.remove(&key).unwrap_or_else(|| {
                added = true;
                let name = if r.name.Buffer.is_null() {
                    if pid == 0 { "Idle".into() } else { "System".into() }
                } else {
                    text(unsafe { std::slice::from_raw_parts(r.name.Buffer, r.name.Length as usize / 2) })
                };
                let (path, accessible) = if pid <= 4 { (None, true) } else { exe_path(pid) };
                Known { exe: Exe::new(&name, path), accessible, cpu: cpu_time }
            });
            let used = (cpu_time - known.cpu).max(0) as f64;
            known.cpu = cpu_time;
            out.push(Proc {
                pid,
                parent: r.parent as u32,
                exe: known.exe.clone(),
                session: r.session,
                start: r.created,
                accessible: known.accessible,
                window: windows.contains(&pid),
                // Memory only this process uses, the number Task Manager shows.
                ram: if r.private_working_set > 0 { r.private_working_set as u64 } else { r.working_set as u64 },
                cpu: if elapsed > 0.0 && pid != 0 { (used / (elapsed * cores) * 100.0).min(100.0) } else { 0.0 },
                gpu: 0.0,
                vram: 0,
            });
            seen.insert(key, known);
            if r.next == 0 {
                break;
            }
            at = unsafe { at.add(r.next as usize) };
        }
        *fresh = added || !self.known.is_empty(); // whatever is left has ended
        self.known = seen;
        out
    }
}

/// The full path of a process's exe, and whether PureFrame was allowed to look.
fn exe_path(pid: u32) -> (Option<String>, bool) {
    unsafe {
        let Some(h) = Handle::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid)) else { return (None, false) };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h.0, 0, buf.as_mut_ptr(), &mut len) != 0;
        (ok.then(|| String::from_utf16_lossy(&buf[..len as usize])), true)
    }
}

// ------------------------------------------------------------------ windows

/// A window someone can see.
#[derive(Clone, Copy)]
pub struct Window {
    pub hwnd: HWND,
    pub pid: u32,
    /// A normal app window you'd see on the taskbar.
    pub is_app: bool,
    /// A standard dialog box, like a "Save changes?" prompt.
    pub is_dialog: bool,
    pub enabled: bool,
}

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn pid_of(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid
}

pub fn windows() -> Vec<Window> {
    unsafe extern "system" fn each(hwnd: HWND, out: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                return 1; // hidden windows don't matter for any decision
            }
            let mut cloaked = 0u32;
            DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4);
            if cloaked != 0 {
                return 1;
            }
            let class = class_name(hwnd);
            let is_app = GetWindow(hwnd, GW_OWNER).is_null()
                && GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0
                && GetWindowTextLengthW(hwnd) > 0
                && !matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd");
            (*(out as *mut Vec<Window>)).push(Window {
                hwnd,
                pid: pid_of(hwnd),
                is_app,
                is_dialog: class == "#32770",
                enabled: IsWindowEnabled(hwnd) != 0,
            });
            1
        }
    }
    let mut out: Vec<Window> = Vec::new();
    unsafe { EnumWindows(Some(each), &raw mut out as LPARAM) };
    out
}

pub fn foreground() -> Option<Foreground> {
    unsafe {
        let hwnd = GetForegroundWindow();
        let pid = pid_of(hwnd);
        if hwnd.is_null() || pid == 0 {
            return None;
        }
        let mut fullscreen = false;
        if !matches!(class_name(hwnd).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
            let mut r: RECT = std::mem::zeroed();
            let mut m: MONITORINFO = std::mem::zeroed();
            m.cbSize = size_of::<MONITORINFO>() as u32;
            if GetWindowRect(hwnd, &mut r) != 0 && GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut m) != 0 {
                let s = m.rcMonitor;
                fullscreen = r.left <= s.left && r.top <= s.top && r.right >= s.right && r.bottom >= s.bottom;
            }
        }
        Some(Foreground { pid, fullscreen })
    }
}
