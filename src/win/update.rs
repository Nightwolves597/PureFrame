//! Getting the newest PureFrame from GitHub and putting it in place of this one. The only part of PureFrame that goes
//! online, and only when you press the button (or switched on the daily look yourself).

use super::{control, optional_fn, wide, OWN_EXE};
use crate::core::update::{newer, Release, LATEST, MOST_BYTES};
use crate::log;
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::time::Duration;

const ARCH: &str = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };

pub fn check(mine: &str) -> Result<Option<Release>, String> {
    newer(&get(LATEST, 4 << 20, |_, _| {})?, mine, ARCH)
}

/// Downloads a version, makes sure it's exactly the file that was published, and saves it next to this one.
pub fn download(r: &Release, progress: impl FnMut(usize, usize)) -> Result<String, String> {
    let file = get(&r.url, MOST_BYTES, progress)?;
    if sha256(&file).as_deref() != Some(&r.sha256) {
        return Err("The download was damaged, so it was thrown away".into());
    }
    let to = format!("{}.new", *OWN_EXE);
    std::fs::write(&to, file).map_err(|_| "PureFrame can't write to the folder it's in. Move it to another folder and try again")?;
    Ok(to)
}

/// Swaps the files and starts the new version, which waits for this one to close. The name stays the same, so
/// shortcuts and automatic start keep working.
pub fn take_over(new: &str) -> bool {
    let old = old_file();
    let _ = std::fs::remove_file(&old);
    // Windows lets a running program be renamed, just not deleted.
    if std::fs::rename(&*OWN_EXE, &old).is_err() {
        return false;
    }
    if std::fs::rename(new, &*OWN_EXE).is_ok() && control::run_as_self(&OWN_EXE, "--wait --show") {
        return true;
    }
    let _ = std::fs::remove_file(&*OWN_EXE);
    let _ = std::fs::rename(&old, &*OWN_EXE);
    false
}

fn old_file() -> PathBuf {
    format!("{}.old", *OWN_EXE).into()
}

/// Deletes the previous version after an update. It may need a moment to close first.
pub fn clean_up() {
    if old_file().exists() {
        std::thread::spawn(|| {
            for _ in 0..30 {
                if std::fs::remove_file(old_file()).is_ok() {
                    log!("Updated to version {}.", super::instance::VERSION);
                    return;
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        });
    }
}

type H = *mut c_void;
/// Closes a connection when it's done.
struct Net(H, extern "system" fn(H) -> i32);
impl Drop for Net {
    fn drop(&mut self) {
        (self.1)(self.0);
    }
}

/// Fetches an https address. Windows checks the certificate, uses your proxy, and refuses to be sent on to plain http.
/// The DLL is loaded here, not when PureFrame starts, so waiting in the tray costs nothing extra.
fn get(url: &str, most: usize, mut progress: impl FnMut(usize, usize)) -> Result<Vec<u8>, String> {
    const OFFLINE: &str = "Couldn't reach GitHub. Check your internet connection";
    const AUTOMATIC_PROXY: u32 = 4;
    const SECURE: u32 = 0x0080_0000;
    const STATUS: u32 = 19;
    const LENGTH: u32 = 5;
    const AS_NUMBER: u32 = 0x2000_0000;
    macro_rules! import {
        ($name:literal, $t:ty) => {
            // Safety: these are the signatures in winhttp.h.
            unsafe { std::mem::transmute::<*const c_void, $t>(optional_fn("winhttp.dll", $name).ok_or(OFFLINE)?) }
        };
    }
    let open = import!(c"WinHttpOpen", extern "system" fn(*const u16, u32, *const u16, *const u16, u32) -> H);
    let timeouts = import!(c"WinHttpSetTimeouts", extern "system" fn(H, i32, i32, i32, i32) -> i32);
    let connect = import!(c"WinHttpConnect", extern "system" fn(H, *const u16, u16, u32) -> H);
    let request = import!(c"WinHttpOpenRequest", extern "system" fn(H, *const u16, *const u16, *const u16, *const u16, *const *const u16, u32) -> H);
    let send = import!(c"WinHttpSendRequest", extern "system" fn(H, *const u16, u32, *const c_void, u32, u32, usize) -> i32);
    let receive = import!(c"WinHttpReceiveResponse", extern "system" fn(H, *mut c_void) -> i32);
    let header = import!(c"WinHttpQueryHeaders", extern "system" fn(H, u32, *const u16, *mut c_void, *mut u32, *mut u32) -> i32);
    let read = import!(c"WinHttpReadData", extern "system" fn(H, *mut c_void, u32, *mut u32) -> i32);
    let close = import!(c"WinHttpCloseHandle", extern "system" fn(H) -> i32);
    let net = |h: H| if h.is_null() { Err(OFFLINE.to_string()) } else { Ok(Net(h, close)) };

    let (host, path) = url.strip_prefix("https://").and_then(|u| u.split_once('/')).ok_or("Not an https address")?;
    let session = net(open(wide(&format!("PureFrame/{}", super::instance::VERSION)).as_ptr(), AUTOMATIC_PROXY, null(), null(), 0))?;
    timeouts(session.0, 10_000, 10_000, 15_000, 30_000);
    let server = net(connect(session.0, wide(host).as_ptr(), 443, 0))?;
    let r = net(request(server.0, wide("GET").as_ptr(), wide(&format!("/{path}")).as_ptr(), null(), null(), null(), SECURE))?;
    if send(r.0, null(), 0, null(), 0, 0, 0) == 0 || receive(r.0, null_mut()) == 0 {
        return Err(OFFLINE.into());
    }
    let number = |what: u32| {
        let (mut n, mut len) = (0u32, 4u32);
        (header(r.0, what | AS_NUMBER, null(), (&raw mut n).cast(), &mut len, null_mut()) != 0).then_some(n)
    };
    match number(STATUS) {
        Some(200) => {}
        Some(403 | 429) => return Err("GitHub is busy. Try again in an hour".into()),
        s => return Err(format!("GitHub answered with error {}", s.unwrap_or(0))),
    }
    let total = number(LENGTH).unwrap_or(0) as usize;
    let (mut all, mut buf) = (vec![], vec![0u8; 64 << 10]);
    loop {
        let mut n = 0;
        if read(r.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0 {
            return Err("The connection dropped".into());
        }
        if n == 0 {
            return Ok(all);
        }
        all.extend_from_slice(&buf[..n as usize]);
        if all.len() > most {
            return Err("The answer was far bigger than it should be".into());
        }
        progress(all.len(), total);
    }
}

fn sha256(data: &[u8]) -> Option<String> {
    const SHA256: usize = 0x41; // a ready-made one, since Windows 10
    type Hash = extern "system" fn(usize, *const u8, u32, *const u8, u32, *mut u8, u32) -> i32;
    // Safety: the signature in bcrypt.h.
    let hash: Hash = unsafe { std::mem::transmute(optional_fn("bcrypt.dll", c"BCryptHash")?) };
    let mut out = [0u8; 32];
    (hash(SHA256, null(), 0, data.as_ptr(), data.len() as u32, out.as_mut_ptr(), 32) == 0).then(|| out.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn checksums_match_the_standard() {
        assert_eq!(super::sha256(b"abc").as_deref(), Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
    }
}
