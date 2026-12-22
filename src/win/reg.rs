//! The few registry calls PureFrame needs.

use super::{text, wide};
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::*;

pub const USER: HKEY = HKEY_CURRENT_USER;
pub const MACHINE: HKEY = HKEY_LOCAL_MACHINE;

pub struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

impl Key {
    pub fn read(root: HKEY, path: &str) -> Option<Key> {
        Self::with(root, path, KEY_READ)
    }
    pub fn write(root: HKEY, path: &str) -> Option<Key> {
        Self::with(root, path, KEY_READ | KEY_WRITE)
    }
    fn with(root: HKEY, path: &str, access: u32) -> Option<Key> {
        let mut k = std::ptr::null_mut();
        let r = unsafe { RegOpenKeyExW(root, wide(path).as_ptr(), 0, access | KEY_WOW64_64KEY, &mut k) };
        (r == ERROR_SUCCESS).then_some(Key(k))
    }
    pub fn create(root: HKEY, path: &str) -> Option<Key> {
        let mut k = std::ptr::null_mut();
        let r = unsafe {
            RegCreateKeyExW(root, wide(path).as_ptr(), 0, std::ptr::null(), 0, KEY_READ | KEY_WRITE, std::ptr::null(), &mut k, std::ptr::null_mut())
        };
        (r == ERROR_SUCCESS).then_some(Key(k))
    }

    /// The raw bytes of a value and its type.
    pub fn raw(&self, name: &str) -> Option<(u32, Vec<u8>)> {
        let n = wide(name);
        let (mut kind, mut len) = (0, 0);
        unsafe {
            if RegQueryValueExW(self.0, n.as_ptr(), std::ptr::null(), &mut kind, std::ptr::null_mut(), &mut len) != ERROR_SUCCESS {
                return None;
            }
            let mut buf = vec![0u8; len as usize];
            if RegQueryValueExW(self.0, n.as_ptr(), std::ptr::null(), &mut kind, buf.as_mut_ptr(), &mut len) != ERROR_SUCCESS {
                return None;
            }
            buf.truncate(len as usize);
            Some((kind, buf))
        }
    }
    pub fn number(&self, name: &str) -> Option<i32> {
        match self.raw(name)? {
            (REG_DWORD, b) => Some(i32::from_le_bytes(b.try_into().ok()?)),
            _ => None,
        }
    }
    pub fn string(&self, name: &str) -> Option<String> {
        match self.raw(name)? {
            (REG_SZ | REG_EXPAND_SZ, b) => Some(text(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())),
            _ => None,
        }
    }
    pub fn set_number(&self, name: &str, v: i32) -> bool {
        self.set(name, REG_DWORD, &v.to_le_bytes())
    }
    pub fn set_string(&self, name: &str, v: &str) -> bool {
        self.set(name, REG_SZ, &wide(v).iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<_>>())
    }
    fn set(&self, name: &str, kind: u32, data: &[u8]) -> bool {
        unsafe { RegSetValueExW(self.0, wide(name).as_ptr(), 0, kind, data.as_ptr(), data.len() as u32) == ERROR_SUCCESS }
    }
    pub fn delete(&self, name: &str) {
        unsafe { RegDeleteValueW(self.0, wide(name).as_ptr()) };
    }
    pub fn subkeys(&self) -> Vec<String> {
        let mut out = vec![];
        let mut buf = [0u16; 256];
        for i in 0.. {
            let mut len = buf.len() as u32;
            let r = unsafe {
                RegEnumKeyExW(self.0, i, buf.as_mut_ptr(), &mut len, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut())
            };
            if r != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&buf[..len as usize]));
        }
        out
    }
}
