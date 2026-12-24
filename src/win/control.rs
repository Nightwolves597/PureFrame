//! The things PureFrame does to processes. Every call checks the process start time, so an action never lands on a
//! different process that happened to get a recycled process ID.

use super::scan::{pid_of, Window};
use super::{wide, Handle};
use crate::core::config::GamePriority;
use crate::core::session::{exe_from_command, reopen_command, ClosedApp};
use crate::core::Key;
use std::ffi::c_void;
use std::path::Path;
use std::sync::{LazyLock, Mutex};
use windows_sys::Win32::Foundation::{FILETIME, HANDLE, STILL_ACTIVE, UNICODE_STRING};
use windows_sys::Win32::Security::*;
use windows_sys::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetShellWindow, PostMessageW, ShowWindowAsync, SW_SHOWMINNOACTIVE, WM_CLOSE};

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtSuspendProcess(h: HANDLE) -> i32;
    fn NtResumeProcess(h: HANDLE) -> i32;
    fn NtQueryInformationProcess(h: HANDLE, class: i32, buf: *mut c_void, len: u32, needed: *mut u32) -> i32;
}

/// True when PureFrame runs as admin.
pub static ELEVATED: LazyLock<bool> = LazyLock::new(|| unsafe {
    let mut t = std::ptr::null_mut();
    if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t) == 0 {
        return false;
    }
    let t = Handle(t);
    let mut e = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut n = 0;
    GetTokenInformation(t.0, TokenElevation, (&raw mut e).cast(), 4, &mut n) != 0 && e.TokenIsElevated != 0
});

/// Opens a process, but only if it's still the same one and still running.
fn open((pid, start): Key, access: u32) -> Option<Handle> {
    unsafe {
        let h = Handle::new(OpenProcess(access | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid))?;
        if start != 0 {
            let [mut c, mut a, mut b, mut d]: [FILETIME; 4] = std::mem::zeroed();
            let same = GetProcessTimes(h.0, &mut c, &mut a, &mut b, &mut d) != 0
                && (c.dwHighDateTime as i64) << 32 | c.dwLowDateTime as i64 == start;
            if !same {
                return None;
            }
        }
        let mut code = 0;
        (GetExitCodeProcess(h.0, &mut code) == 0 || code == STILL_ACTIVE as u32).then_some(h)
    }
}

pub fn is_alive(k: Key) -> bool {
    open(k, 0).is_some()
}
/// Whether PureFrame is allowed to pause and end this process (not when it runs as admin and PureFrame doesn't).
pub fn can_control(k: Key) -> bool {
    open(k, PROCESS_SUSPEND_RESUME | PROCESS_TERMINATE).is_some()
}
pub fn suspend(k: Key) -> bool {
    open(k, PROCESS_SUSPEND_RESUME).is_some_and(|h| unsafe { NtSuspendProcess(h.0) >= 0 })
}
pub fn resume(k: Key) -> bool {
    open(k, PROCESS_SUSPEND_RESUME).is_some_and(|h| unsafe { NtResumeProcess(h.0) >= 0 })
}
pub fn terminate(k: Key) -> bool {
    match open(k, PROCESS_TERMINATE) {
        Some(h) => unsafe { TerminateProcess(h.0, 1) != 0 },
        None => !is_alive(k),
    }
}
/// Moves a process's memory out of RAM. Windows brings it back by itself when the app runs again.
pub fn trim(k: Key) -> bool {
    open(k, PROCESS_QUERY_INFORMATION | PROCESS_SET_QUOTA).is_some_and(|h| unsafe { K32EmptyWorkingSet(h.0) != 0 })
}
pub fn priority(k: Key) -> Option<u32> {
    open(k, 0).map(|h| unsafe { GetPriorityClass(h.0) }).filter(|p| *p != 0)
}
pub fn set_priority(k: Key, class: u32) -> bool {
    open(k, PROCESS_SET_INFORMATION).is_some_and(|h| unsafe { SetPriorityClass(h.0, class) != 0 })
}
/// Windows' efficiency mode (the leaf in Task Manager): slow, power-saving CPU time, so it can't steal any from the game.
pub fn set_efficiency(k: Key, on: bool) -> bool {
    open(k, PROCESS_SET_INFORMATION).is_some_and(|h| efficiency(h.0, on))
}

fn efficiency(h: HANDLE, on: bool) -> bool {
    let flag = if on { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 };
    let s = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: flag, StateMask: flag };
    unsafe { SetProcessInformation(h, ProcessPowerThrottling, (&raw const s).cast(), size_of_val(&s) as u32) != 0 }
}

/// PureFrame itself: low priority and efficiency mode, so its own checks never cost the game a frame.
pub fn make_self_light() {
    unsafe {
        SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
        efficiency(GetCurrentProcess(), true);
    }
}
/// Gives back every bit of RAM PureFrame isn't using right now.
pub fn trim_self() {
    unsafe { K32EmptyWorkingSet(GetCurrentProcess()) };
}

pub fn priority_class(p: GamePriority) -> u32 {
    match p {
        GamePriority::Normal => NORMAL_PRIORITY_CLASS,
        GamePriority::AboveNormal => ABOVE_NORMAL_PRIORITY_CLASS,
        GamePriority::High => HIGH_PRIORITY_CLASS,
    }
}

/// The full command line of a process, used to reopen it exactly as it was.
pub fn command_line(pid: u32) -> Option<String> {
    const COMMAND_LINE: i32 = 60;
    unsafe {
        let h = Handle::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid))?;
        let mut need = 0;
        NtQueryInformationProcess(h.0, COMMAND_LINE, std::ptr::null_mut(), 0, &mut need);
        if need == 0 || need > 1 << 20 {
            return None;
        }
        let mut buf = vec![0u64; need as usize / 8 + 1];
        if NtQueryInformationProcess(h.0, COMMAND_LINE, buf.as_mut_ptr().cast(), need, &mut need) < 0 {
            return None;
        }
        let s = &*buf.as_ptr().cast::<UNICODE_STRING>();
        if s.Buffer.is_null() || s.Length == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(std::slice::from_raw_parts(s.Buffer, s.Length as usize / 2)))
    }
}

/// The app ID of a Microsoft Store app. None for normal apps.
pub fn store_app_id(pid: u32) -> Option<String> {
    unsafe {
        let h = Handle::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid))?;
        let mut buf = [0u16; 256];
        let mut len = buf.len() as u32;
        (GetApplicationUserModelId(h.0, &mut len, buf.as_mut_ptr()) == 0).then(|| super::text(&buf))
    }
}

/// Puts a window on the taskbar without waiting for its app.
pub fn minimize(w: &Window) {
    unsafe { ShowWindowAsync(w.hwnd, SW_SHOWMINNOACTIVE) };
}

/// Asks windows to close, the same as clicking their X.
pub fn ask_to_close(windows: &[Window]) {
    for w in windows {
        unsafe { PostMessageW(w.hwnd, WM_CLOSE, 0, 0) };
    }
}

// ------------------------------------------------------------------ starting things

/// Starts an app again. Store apps go through the shell by app ID. When PureFrame runs as admin, apps are started
/// with the normal user's rights (borrowed from Explorer), not as admin.
pub fn reopen(app: &ClosedApp, minimized: bool) -> bool {
    if let Some(id) = app.app_user_model_id.as_deref().filter(|i| !i.trim().is_empty()) {
        return run("explorer.exe", &format!("shell:AppsFolder\\{id}"));
    }
    let cmd = reopen_command(app);
    let Some(exe) = app.path.clone().or_else(|| exe_from_command(&cmd).map(str::to_string)) else { return false };
    if !Path::new(&exe).is_file() {
        return false;
    }
    start(Some(&exe), &cmd, minimized || !app.had_window, true)
}

/// Runs a program without waiting for it.
pub fn run(exe: &str, args: &str) -> bool {
    start(None, &format!("\"{exe}\" {args}"), false, true)
}

/// The same, but as admin if PureFrame is.
pub fn run_as_self(exe: &str, args: &str) -> bool {
    start(None, &format!("\"{exe}\" {args}"), false, false)
}

fn start(exe: Option<&str>, cmd: &str, minimized: bool, as_user: bool) -> bool {
    unsafe {
        let mut si: STARTUPINFOW = std::mem::zeroed();
        si.cb = size_of::<STARTUPINFOW>() as u32;
        if minimized {
            si.dwFlags = STARTF_USESHOWWINDOW;
            si.wShowWindow = SW_SHOWMINNOACTIVE as u16;
        }
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        // The exe is passed separately so a command line with unquoted spaces can't start the wrong program.
        let exe_w = exe.map(wide);
        let exe_p = exe_w.as_ref().map_or(std::ptr::null(), |e| e.as_ptr());
        let dir = exe.and_then(|e| Path::new(e).parent()).map(|d| wide(&d.to_string_lossy()));
        let dir_p = dir.as_ref().map_or(std::ptr::null(), |d| d.as_ptr());
        let mut cmd_w = wide(cmd);
        // PureFrame runs at low priority, and Windows passes that on to anything it starts unless told otherwise.
        let flags = CREATE_UNICODE_ENVIRONMENT | NORMAL_PRIORITY_CLASS;

        let mut ok = false;
        if let Some(t) = (as_user && *ELEVATED).then(shell_user).flatten() {
            ok = CreateProcessWithTokenW(t.0, 0, exe_p, cmd_w.as_mut_ptr(), flags, std::ptr::null(), dir_p, &si, &mut pi) != 0;
        }
        if !ok {
            let none = std::ptr::null();
            ok = CreateProcessW(exe_p, cmd_w.as_mut_ptr(), none, none, 0, flags, std::ptr::null(), dir_p, &si, &mut pi) != 0;
        }
        if ok {
            drop((Handle(pi.hThread), Handle(pi.hProcess)));
        }
        ok
    }
}

/// The desktop's rights from before it was closed, so it can be started again the way it was.
static REMEMBERED: Mutex<Option<User>> = Mutex::new(None);
struct User(Handle);
// Safety: a handle belongs to the whole process, not to one thread.
unsafe impl Send for User {}

pub fn remember_user() {
    if let Some(u) = desktop_user() {
        *REMEMBERED.lock().unwrap() = Some(User(u));
    }
}

/// The rights of the normal, not-admin user.
fn shell_user() -> Option<Handle> {
    desktop_user().or_else(|| copy_token(REMEMBERED.lock().unwrap().as_ref()?.0.0))
}

/// Taken from the desktop, which always belongs to the normal user.
fn desktop_user() -> Option<Handle> {
    unsafe {
        let shell = Handle::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid_of(GetShellWindow())))?;
        let mut t = std::ptr::null_mut();
        if OpenProcessToken(shell.0, TOKEN_DUPLICATE, &mut t) == 0 {
            return None;
        }
        let t = Handle(t);
        copy_token(t.0)
    }
}

/// A copy that programs can be started with.
fn copy_token(t: HANDLE) -> Option<Handle> {
    unsafe {
        let access = TOKEN_QUERY | TOKEN_ASSIGN_PRIMARY | TOKEN_DUPLICATE | TOKEN_ADJUST_DEFAULT | TOKEN_ADJUST_SESSIONID;
        let mut primary = std::ptr::null_mut();
        let ok = DuplicateTokenEx(t, access, std::ptr::null(), SecurityImpersonation, TokenPrimary, &mut primary) != 0;
        ok.then_some(Handle(primary))
    }
}
