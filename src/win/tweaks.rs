//! Windows settings and services changed during a game. Each change remembers the old value and is put back after.

use super::control::ELEVATED;
use super::reg::{Key, MACHINE, USER};
use super::{optional_fn, wide};
use crate::core::services;
use crate::core::session::{exe_from_command, RegistryChange};
use crate::log;
use std::collections::HashSet;
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Services::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// ------------------------------------------------------------------ services

struct Sc(SC_HANDLE);
impl Drop for Sc {
    fn drop(&mut self) {
        unsafe { CloseServiceHandle(self.0) };
    }
}
impl Sc {
    fn manager() -> Option<Sc> {
        let h = unsafe { OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT) };
        (!h.is_null()).then_some(Sc(h))
    }
    fn open(&self, name: &str, access: u32) -> Option<Sc> {
        let h = unsafe { OpenServiceW(self.0, wide(name).as_ptr(), access | SERVICE_QUERY_STATUS) };
        (!h.is_null()).then_some(Sc(h))
    }
    fn status(&self) -> SERVICE_STATUS {
        let mut s = unsafe { std::mem::zeroed() };
        unsafe { QueryServiceStatus(self.0, &mut s) };
        s
    }
    fn others_need_it(&self) -> bool {
        let (mut need, mut n) = (0, 0);
        // Asking with no room succeeds only when there's nothing to list.
        unsafe { EnumDependentServicesW(self.0, SERVICE_ACTIVE, std::ptr::null_mut(), 0, &mut need, &mut n) == 0 }
    }
}

/// Everything that's running and isn't a driver.
fn running_services() -> Vec<String> {
    const DRIVERS: u32 = SERVICE_KERNEL_DRIVER | SERVICE_FILE_SYSTEM_DRIVER | SERVICE_RECOGNIZER_DRIVER;
    const EVERY_KIND: u32 = 0x3FF; // including the ones for one signed-in person
    unsafe {
        let m = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE);
        if m.is_null() {
            return vec![];
        }
        let m = Sc(m);
        let (mut names, mut buf, mut from) = (vec![], vec![0u64; 32 << 10], 0);
        for _ in 0..20 {
            let (mut need, mut n) = (0, 0);
            let room = (buf.len() * 8) as u32;
            let all = EnumServicesStatusExW(
                m.0, SC_ENUM_PROCESS_INFO, EVERY_KIND, SERVICE_ACTIVE, buf.as_mut_ptr().cast(), room, &mut need, &mut n, &mut from, std::ptr::null(),
            ) != 0;
            // Safety: Windows wrote n of these at the start of buf, and their names after them.
            for s in std::slice::from_raw_parts(buf.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(), n as usize) {
                let st = &s.ServiceStatusProcess;
                if st.dwServiceType & DRIVERS == 0 && st.dwCurrentState == SERVICE_RUNNING {
                    let len = (0..).take_while(|i| *s.lpServiceName.add(*i) != 0).count();
                    names.push(String::from_utf16_lossy(std::slice::from_raw_parts(s.lpServiceName, len)));
                }
            }
            if all || n == 0 || from == 0 {
                break;
            }
        }
        names
    }
}

const SERVICES_KEY: &str = r"SYSTEM\CurrentControlSet\Services";

/// Whether a service is one of Windows' own, going by the files it runs from.
fn is_windows_own(name: &str) -> bool {
    let read = |path: &str, value: &str| Key::read(MACHINE, path).and_then(|k| k.string(value)).unwrap_or_default().to_lowercase();
    let base = format!(r"{SERVICES_KEY}\{name}");
    let image = read(&base, "ImagePath");
    let in_windows = |p: &str| [r"%systemroot%\", r"%windir%\", r"c:\windows\"].iter().any(|w| p.starts_with(w));
    // Other programs can also live inside svchost, so the file it loads counts too.
    let dll = read(&format!(r"{base}\Parameters"), "ServiceDll");
    image.contains(r"\svchost.exe") && (dll.is_empty() || (in_windows(&dll) && !dll.contains(r"\driverstore\")))
}

/// Which services to stop.
pub struct Stopping<'a> {
    /// Your close list: services behind these exes stop too.
    pub close_list: &'a [String],
    /// Everything Windows doesn't need, not only the ones known to be useless.
    pub strip: bool,
}

/// Stops services and reports each one the moment it's stopped, so a crash halfway can still be undone.
pub fn stop_services(how: &Stopping, mut stopped: impl FnMut(&str)) {
    let Some(m) = Sc::manager().filter(|_| *ELEVATED) else { return };
    let yours = services_of(how.close_list);
    let mut left: Vec<String> = running_services();
    left.retain(|n| {
        services::extra(n).is_some() || yours.iter().any(|y| y.eq_ignore_ascii_case(n)) || (how.strip && !services::needed(n) && is_windows_own(n))
    });
    let mut done: Vec<String> = vec![];
    // One service can hold up another, so what's left is tried again once those are gone.
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        left.retain(|name| {
            // Not allowed: Windows protects a few.
            let Some(s) = m.open(name, SERVICE_STOP | SERVICE_ENUMERATE_DEPENDENTS) else { return false };
            let mut st = s.status();
            if st.dwCurrentState != SERVICE_RUNNING || st.dwControlsAccepted & SERVICE_ACCEPT_STOP == 0 {
                return false;
            }
            if s.others_need_it() || unsafe { ControlService(s.0, SERVICE_CONTROL_STOP, &mut st) } == 0 {
                return true;
            }
            stopped(name);
            done.push(match services::extra(name) {
                Some(what) => what.into(),
                None => name.clone(),
            });
            false
        });
        if left.is_empty() || Instant::now() > end {
            break;
        }
        std::thread::sleep(Duration::from_millis(400));
    }
    if !done.is_empty() {
        log!("Stopped {} Windows services: {}", done.len(), done.join(", "));
    }
}

/// Stops services a game never needs that came back by themselves (Windows Update likes to).
pub fn stop_again(mut stopped: impl FnMut(&str)) {
    let Some(m) = Sc::manager().filter(|_| *ELEVATED) else { return };
    for name in running_services().iter().filter(|n| services::extra(n).is_some()) {
        let Some(s) = m.open(name, SERVICE_STOP | SERVICE_ENUMERATE_DEPENDENTS) else { continue };
        let mut st = s.status();
        if st.dwControlsAccepted & SERVICE_ACCEPT_STOP != 0 && !s.others_need_it() && unsafe { ControlService(s.0, SERVICE_CONTROL_STOP, &mut st) } != 0 {
            stopped(name);
        }
    }
}

pub fn start_services(names: &[String]) -> usize {
    let Some(m) = Sc::manager() else { return 0 };
    names
        .iter()
        .rev() // the last one stopped is what the others were waiting for
        .filter(|name| {
            let Some(s) = m.open(name, SERVICE_START) else {
                log!("Couldn't start {name} again. Restarting the PC brings it back.");
                return false;
            };
            let end = Instant::now() + Duration::from_secs(4);
            while s.status().dwCurrentState == SERVICE_STOP_PENDING && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(100));
            }
            // Another one may have started it already.
            s.status().dwCurrentState != SERVICE_STOPPED || unsafe { StartServiceW(s.0, 0, std::ptr::null()) } != 0
        })
        .count()
}

/// Services running in their own process whose exe is one of these names.
fn services_of(exes: &[String]) -> Vec<String> {
    let base = SERVICES_KEY;
    let Some(k) = Key::read(MACHINE, base).filter(|_| !exes.is_empty()) else { return vec![] };
    let mut names = k.subkeys();
    names.retain(|s| {
        let image = Key::read(MACHINE, &format!(r"{base}\{s}")).and_then(|k| k.string("ImagePath")).unwrap_or_default();
        let exe = exe_from_command(&image).unwrap_or("").rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
        exe != "svchost.exe" && exes.contains(&exe)
    });
    names
}

// ------------------------------------------------------------------ small per-user settings

const GAME_DVR: &str = r"Software\Microsoft\Windows\CurrentVersion\GameDVR";
const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

/// Game Bar's "record what happened" keeps a rolling video buffer encoded on the GPU. Only that is paused: recording
/// or taking a clip yourself (Win+Alt+R) keeps working. Returns what to undo.
pub fn pause_recording() -> Option<RegistryChange> {
    let name = "HistoricalCaptureEnabled";
    let k = Key::write(USER, GAME_DVR)?;
    let old = k.number(name).filter(|v| *v != 0)?;
    k.set_number(name, 0).then(|| RegistryChange { path: GAME_DVR.into(), name: name.into(), original: Some(old) })
}

pub fn undo(c: &RegistryChange) {
    let Some(k) = Key::write(USER, &c.path) else { return };
    match c.original {
        Some(v) => drop(k.set_number(&c.name, v)),
        None => k.delete(&c.name),
    }
}

/// Turns see-through effects off. Returns the old value if that changed anything.
pub fn transparency_off() -> Option<i32> {
    let old = Key::read(USER, PERSONALIZE)?.number("EnableTransparency").filter(|v| *v != 0)?;
    set_transparency(0).then_some(old)
}

pub fn set_transparency(v: i32) -> bool {
    let ok = Key::write(USER, PERSONALIZE).is_some_and(|k| k.set_number("EnableTransparency", v));
    let (what, mut r) = (wide("ImmersiveColorSet"), 0);
    unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, what.as_ptr() as isize, SMTO_ABORTIFHUNG, 1000, &mut r) };
    ok
}

/// Turns window animations off. True if they were on.
pub fn animations_off() -> bool {
    let mut on = 0i32;
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0) != 0 && on != 0 && set_animations(false) }
}

pub fn set_animations(on: bool) -> bool {
    unsafe { SystemParametersInfoW(SPI_SETCLIENTAREAANIMATION, 0, on as usize as *mut _, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) != 0 }
}

// ------------------------------------------------------------------ power mode (Settings > System > Power)

pub const BEST_PERFORMANCE: &str = "ded574b5-45a0-4f42-8737-46345c09c238";

type Guid = windows_sys::core::GUID;

/// On some PCs Windows never answers these two calls, so they get a thread of their own and a time limit.
fn in_time<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new().stack_size(256 << 10).spawn(move || tx.send(f())).ok()?;
    rx.recv_timeout(Duration::from_secs(3)).ok()
}

pub fn power_mode() -> Option<String> {
    in_time(read_power_mode)?
}

/// None: Windows didn't answer, so it may still change later.
pub fn set_power_mode(id: &str) -> Option<bool> {
    let id = id.to_string();
    in_time(move || write_power_mode(&id))
}

fn read_power_mode() -> Option<String> {
    let f = optional_fn("powrprof.dll", c"PowerGetActualOverlayScheme")?;
    let f: extern "system" fn(*mut Guid) -> u32 = unsafe { std::mem::transmute(f) };
    let mut g = Guid::from_u128(0);
    let d = |g: &Guid| {
        let e = g.data4;
        let tail = e[2..].iter().map(|b| format!("{b:02x}")).collect::<String>();
        format!("{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{tail}", g.data1, g.data2, g.data3, e[0], e[1])
    };
    (f(&mut g) == 0).then(|| d(&g))
}

fn write_power_mode(id: &str) -> bool {
    let Some(f) = optional_fn("powrprof.dll", c"PowerSetActiveOverlayScheme") else { return false };
    let Ok(n) = u128::from_str_radix(&id.replace('-', ""), 16) else { return false };
    let g = Guid::from_u128(n);
    // A 16-byte struct is passed by address on 64-bit Windows for x64, and in registers on ARM: let the compiler decide.
    let f: extern "system" fn(Guid) -> u32 = unsafe { std::mem::transmute(f) };
    f(g) == 0
}

pub fn power_mode_name(id: &str) -> &str {
    match id {
        BEST_PERFORMANCE => "Best performance",
        "3af9b8d9-7c97-431d-ad78-34a8bfea439f" => "Better performance",
        "961cc777-2547-4f9d-8174-7d86181b8a7a" => "Best power efficiency",
        "00000000-0000-0000-0000-000000000000" => "Balanced",
        other => other,
    }
}

// ------------------------------------------------------------------ games Windows knows about

/// Exe paths (lower case) Windows has recorded as games, used by Game Mode and Game Bar.
#[derive(Default)]
pub struct WindowsGames {
    paths: HashSet<String>,
    read: Option<Instant>,
}

impl WindowsGames {
    pub fn get(&mut self) -> &HashSet<String> {
        if self.read.is_none_or(|t| t.elapsed() > Duration::from_secs(120)) {
            self.read = Some(Instant::now());
            let base = r"System\GameConfigStore\Children";
            let keys = Key::read(USER, base).map(|k| k.subkeys()).unwrap_or_default();
            self.paths = keys
                .iter()
                .filter_map(|s| Some(Key::read(USER, &format!(r"{base}\{s}"))?.string("MatchedExeFullPath")?.to_lowercase()))
                .filter(|p| p.ends_with(".exe"))
                .collect();
        }
        &self.paths
    }
}
