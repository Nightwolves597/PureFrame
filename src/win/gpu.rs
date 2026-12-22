//! Per-process GPU load and video memory from Windows' own counters (the ones Task Manager shows). Works with any
//! NVIDIA, AMD or Intel driver. Only read while the window is open or a possible game is being checked; the rest of
//! the time the counters are closed.

use super::reg::{Key, MACHINE};
use super::{optional_fn, text, wide};
use crate::log;
use std::collections::HashMap;
use std::ffi::c_void;
use windows_sys::Win32::System::Performance::*;

/// Lets the load of a process with several threads on the card go past 100 before it's added up.
const NOCAP100: u32 = 0x8000;

struct Query {
    query: PDH_HQUERY,
    counters: Vec<PDH_HCOUNTER>,
}
impl Drop for Query {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}
impl Query {
    fn open(paths: &[&str]) -> Option<Query> {
        unsafe {
            let mut query = std::ptr::null_mut();
            if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
                return None;
            }
            let mut q = Query { query, counters: vec![] };
            for p in paths {
                let mut c = std::ptr::null_mut();
                if PdhAddEnglishCounterW(query, wide(p).as_ptr(), 0, &mut c) != 0 {
                    return None;
                }
                q.counters.push(c);
            }
            Some(q)
        }
    }

    /// Calls `f` with every instance's name and value.
    fn each(&self, counter: usize, format: u32, mut f: impl FnMut(&str, &PDH_FMT_COUNTERVALUE)) -> bool {
        unsafe {
            let (mut size, mut count) = (0, 0);
            if PdhGetFormattedCounterArrayW(self.counters[counter], format, &mut size, &mut count, std::ptr::null_mut()) != PDH_MORE_DATA {
                return false;
            }
            let mut buf = vec![0u64; size as usize / 8 + 1];
            let items = buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if PdhGetFormattedCounterArrayW(self.counters[counter], format, &mut size, &mut count, items) != 0 {
                return false;
            }
            for it in std::slice::from_raw_parts(items, count as usize) {
                if it.FmtValue.CStatus == PDH_CSTATUS_VALID_DATA || it.FmtValue.CStatus == PDH_CSTATUS_NEW_DATA {
                    let mut n = 0;
                    while *it.szName.add(n) != 0 {
                        n += 1;
                    }
                    f(&String::from_utf16_lossy(std::slice::from_raw_parts(it.szName, n)).to_lowercase(), &it.FmtValue);
                }
            }
            true
        }
    }
}

/// Names look like "pid_1234_luid_0x00000000_0x0000d1b3_phys_0_eng_0_engtype_3d".
fn pid_in(name: &str) -> Option<u32> {
    name.strip_prefix("pid_")?.split('_').next()?.parse().ok()
}

#[derive(Default)]
pub struct Gpu {
    memory: Option<Query>,
    engines: Option<Query>,
    failures: u32,
    ready: bool,
    pub name: String,
    pub vram_total: u64,
    /// How the counters name the card games run on. None: count all of them together.
    luid: Option<String>,

    pub load_by_pid: HashMap<u32, f64>,
    pub vram_by_pid: HashMap<u32, u64>,
    pub vram_used: u64,
    pub load: f64,
}

impl Gpu {
    pub fn available(&self) -> bool {
        self.failures < 3
    }

    fn on_card(&self, instance: &str) -> bool {
        self.luid.as_ref().is_none_or(|l| instance.contains(l.as_str()))
    }

    fn identify(&mut self) {
        self.ready = true;
        let card = cards().into_iter().max_by_key(|c| c.memory);
        let known = registry_cards();
        let same = card.as_ref().and_then(|c| known.iter().find(|r| r.0 == c.name && r.1 > 0));
        let (name, total) = match (same, &card) {
            (Some(r), _) => r.clone(),
            (None, Some(c)) => (c.name.clone(), c.memory),
            (None, None) => known.into_iter().max_by_key(|r| r.1).unwrap_or_default(),
        };
        (self.name, self.vram_total, self.luid) = (name, total, card.map(|c| c.luid));
    }

    pub fn update(&mut self, with_load: bool) {
        if !self.available() {
            return;
        }
        if !self.ready {
            self.identify();
        }
        if self.read_memory() && (!with_load || self.read_load()) {
            self.failures = 0;
        } else {
            self.failures += 1;
            if !self.available() {
                self.close();
                log!("Windows' GPU counters don't work on this PC, so video memory and GPU load aren't shown.");
            }
        }
    }

    fn read_memory(&mut self) -> bool {
        if self.memory.is_none() {
            self.memory = Query::open(&[r"\GPU Process Memory(*)\Dedicated Usage", r"\GPU Adapter Memory(*)\Dedicated Usage"]);
        }
        let Some(q) = &self.memory else { return false };
        if unsafe { PdhCollectQueryData(q.query) } != 0 {
            return false;
        }
        let mut adapters: Vec<(String, u64)> = vec![];
        q.each(1, PDH_FMT_LARGE, |n, v| adapters.push((n.to_string(), unsafe { v.Anonymous.largeValue }.max(0) as u64)));
        // A driver reset or update gives the card a new ID: look it up again, or count every card.
        if !adapters.is_empty() && !adapters.iter().any(|a| self.on_card(&a.0)) {
            self.luid = cards().into_iter().max_by_key(|c| c.memory).map(|c| c.luid);
            if !adapters.iter().any(|a| self.on_card(&a.0)) {
                self.luid = None;
            }
        }
        let mut by_pid = HashMap::new();
        let Some(q) = &self.memory else { return false };
        q.each(0, PDH_FMT_LARGE, |n, v| {
            if let (Some(pid), true) = (pid_in(n), self.on_card(n)) {
                *by_pid.entry(pid).or_insert(0) += unsafe { v.Anonymous.largeValue }.max(0) as u64;
            }
        });
        self.vram_used = adapters.iter().filter(|a| self.on_card(&a.0)).map(|a| a.1).sum();
        self.vram_by_pid = by_pid;
        true
    }

    /// Per process and engine type (3D, video decode...); the busiest type is the process's load.
    fn read_load(&mut self) -> bool {
        let first = self.engines.is_none();
        if first {
            self.engines = Query::open(&[r"\GPU Engine(*)\Utilization Percentage"]);
        }
        let Some(q) = &self.engines else { return false };
        if unsafe { PdhCollectQueryData(q.query) } != 0 {
            return false;
        }
        if first {
            return true; // load is a rate, so it takes two readings
        }
        let mut load: HashMap<(u32, String), f64> = HashMap::new();
        let mut totals: HashMap<String, f64> = HashMap::new();
        q.each(0, PDH_FMT_DOUBLE | NOCAP100, |n, v| {
            let v = unsafe { v.Anonymous.doubleValue };
            let Some(pid) = pid_in(n).filter(|_| v > 0.0) else { return };
            let engine = n.rsplit_once("engtype_").map_or("?", |x| x.1);
            *load.entry((pid, engine.to_string())).or_default() += v;
            if self.on_card(n) {
                *totals.entry(engine.to_string()).or_default() += v;
            }
        });
        let mut by_pid: HashMap<u32, f64> = HashMap::new();
        for ((pid, _), v) in load {
            let e = by_pid.entry(pid).or_default();
            *e = e.max(v).min(100.0);
        }
        self.load_by_pid = by_pid;
        self.load = totals.into_values().fold(0.0, f64::max).min(100.0);
        true
    }

    /// Lets go of the counters while nobody is looking.
    pub fn close(&mut self) {
        (self.memory, self.engines) = (None, None);
        (self.load_by_pid, self.vram_by_pid) = Default::default();
    }

    pub fn is_open(&self) -> bool {
        self.memory.is_some()
    }
}

// ------------------------------------------------------------------ which cards there are

struct Card {
    name: String,
    memory: u64,
    luid: String,
}

#[repr(C)]
struct AdapterDesc {
    description: [u16; 128],
    ids: [u32; 4],
    dedicated: usize,
    dedicated_system: usize,
    shared: usize,
    luid_low: u32,
    luid_high: i32,
    flags: u32,
}

/// Real graphics cards, from Windows' graphics layer. Most gaming laptops have two, and only the one games run on
/// should count as "your video memory".
fn cards() -> Vec<Card> {
    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);
    const FACTORY1: Guid = Guid(0x770aae78, 0xf26f, 0x4dba, [0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87]);
    type Com = *mut *const *const c_void;
    unsafe fn method(o: Com, slot: usize) -> *const c_void {
        unsafe { *(*o).add(slot) }
    }
    unsafe fn release(o: Com) {
        unsafe { std::mem::transmute::<*const c_void, extern "system" fn(Com) -> u32>(method(o, 2))(o) };
    }

    let mut out = vec![];
    let Some(create) = optional_fn("dxgi.dll", c"CreateDXGIFactory1") else { return out };
    unsafe {
        let create: extern "system" fn(*const Guid, *mut Com) -> i32 = std::mem::transmute(create);
        let mut factory: Com = std::ptr::null_mut();
        if create(&FACTORY1, &mut factory) < 0 || factory.is_null() {
            return out;
        }
        let next: extern "system" fn(Com, u32, *mut Com) -> i32 = std::mem::transmute(method(factory, 12)); // EnumAdapters1
        for i in 0..16 {
            let mut a: Com = std::ptr::null_mut();
            if next(factory, i, &mut a) < 0 || a.is_null() {
                break;
            }
            let describe: extern "system" fn(Com, *mut AdapterDesc) -> i32 = std::mem::transmute(method(a, 10)); // GetDesc1
            let mut d: AdapterDesc = std::mem::zeroed();
            let real = describe(a, &mut d) >= 0 && d.flags & 3 == 0; // not remote, not software
            if real {
                out.push(Card {
                    name: text(&d.description).trim().to_string(),
                    memory: d.dedicated as u64,
                    luid: format!("luid_0x{:08x}_0x{:08x}", d.luid_high, d.luid_low),
                });
            }
            release(a);
        }
        release(factory);
    }
    out
}

/// Graphics cards and their memory as the display driver wrote them down (exact even above 4 GB).
fn registry_cards() -> Vec<(String, u64)> {
    let base = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let Some(k) = Key::read(MACHINE, base) else { return vec![] };
    let names = k.subkeys().into_iter().filter(|s| s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()));
    names
        .filter_map(|s| {
            let k = Key::read(MACHINE, &format!(r"{base}\{s}"))?;
            let name = k.string("DriverDesc").filter(|n| !n.is_empty() && !n.contains("Basic Display") && !n.contains("Remote"))?;
            let size = ["HardwareInformation.qwMemorySize", "HardwareInformation.MemorySize"].iter().find_map(|v| {
                let mut b = k.raw(v)?.1;
                b.resize(8, 0);
                Some(u64::from_le_bytes(b.try_into().ok()?)).filter(|n| *n > 0)
            });
            Some((name, size.unwrap_or(0)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn pids_are_read_from_counter_names() {
        assert_eq!(super::pid_in("pid_1234_luid_0x0_0xd1b3_phys_0"), Some(1234));
        assert_eq!(super::pid_in("luid_0x0_0xd1b3"), None);
    }
}
