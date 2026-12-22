//! Whole-PC memory and CPU load.

use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::ProcessStatus::{K32GetPerformanceInfo, PERFORMANCE_INFORMATION};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::GetSystemTimes;

#[derive(Default)]
pub struct System {
    previous: Option<(i64, i64)>,
    pub ram_total: u64,
    pub ram_free: u64,
    /// Memory Windows itself holds for the kernel and drivers.
    pub ram_kernel: u64,
    pub cpu: f64,
}

impl System {
    pub fn update(&mut self) {
        unsafe {
            let mut m: MEMORYSTATUSEX = std::mem::zeroed();
            m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
            if GlobalMemoryStatusEx(&mut m) != 0 {
                (self.ram_total, self.ram_free) = (m.ullTotalPhys, m.ullAvailPhys);
            }
            let mut p: PERFORMANCE_INFORMATION = std::mem::zeroed();
            if K32GetPerformanceInfo(&mut p, size_of::<PERFORMANCE_INFORMATION>() as u32) != 0 {
                self.ram_kernel = p.KernelTotal as u64 * p.PageSize as u64;
            }
            let [mut idle, mut kernel, mut user]: [FILETIME; 3] = std::mem::zeroed();
            if GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0 {
                let n = |t: FILETIME| (t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64;
                let (idle, total) = (n(idle), n(kernel) + n(user)); // kernel time includes idle time
                if let Some((i, t)) = self.previous.replace((idle, total)).filter(|p| total > p.1) {
                    self.cpu = (100.0 * (1.0 - (idle - i) as f64 / (total - t) as f64)).clamp(0.0, 100.0);
                }
            }
        }
    }
}
