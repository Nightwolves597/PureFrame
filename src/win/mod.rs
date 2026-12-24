//! Everything that talks to Windows.

pub mod control;
pub mod gpu;
pub mod instance;
pub mod log;
pub mod network;
pub mod reg;
pub mod scan;
pub mod startup;
pub mod system;
pub mod taskbar;
pub mod tweaks;
pub mod update;

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::LazyLock;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, SYSTEMTIME};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

/// Text for Windows: UTF-16 with a zero at the end.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Text from Windows, up to the first zero.
pub fn text(w: &[u16]) -> String {
    String::from_utf16_lossy(&w[..w.iter().position(|c| *c == 0).unwrap_or(w.len())])
}

/// A Windows handle that closes itself.
pub struct Handle(pub HANDLE);

impl Handle {
    pub fn new(h: HANDLE) -> Option<Handle> {
        (!h.is_null() && h != INVALID_HANDLE_VALUE).then_some(Handle(h))
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// A function from a Windows DLL that not every Windows build has.
pub fn optional_fn(dll: &str, name: &std::ffi::CStr) -> Option<*const c_void> {
    unsafe {
        let m = LoadLibraryExW(wide(dll).as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if m.is_null() {
            return None;
        }
        GetProcAddress(m, name.as_ptr().cast()).map(|f| f as *const c_void)
    }
}

pub fn local_time() -> SYSTEMTIME {
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    t
}

/// This moment as a UTC FILETIME, the unit process start times come in.
pub fn now_filetime() -> i64 {
    const EPOCH: i64 = 116_444_736_000_000_000; // 1601 to 1970
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    EPOCH + (d.as_nanos() / 100) as i64
}

fn folder(var: &str) -> PathBuf {
    std::env::var_os(var).map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("PureFrame")
}

pub static CONFIG_DIR: LazyLock<PathBuf> = LazyLock::new(|| folder("APPDATA"));
pub static DATA_DIR: LazyLock<PathBuf> = LazyLock::new(|| folder("LOCALAPPDATA"));
pub static CONFIG_FILE: LazyLock<PathBuf> = LazyLock::new(|| CONFIG_DIR.join("config.json"));
pub static SESSION_FILE: LazyLock<PathBuf> = LazyLock::new(|| DATA_DIR.join("session.json"));

/// The exe that's running now.
pub static OWN_EXE: LazyLock<String> =
    LazyLock::new(|| std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default());
