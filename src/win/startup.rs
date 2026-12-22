//! "Start automatically with Windows". Normally through the current user's Run key (no admin needed). When PureFrame
//! runs as admin, a scheduled task starts it as admin at sign-in instead, without a prompt, so it can pause Windows
//! services every time.

use super::control::ELEVATED;
use super::reg::{Key, USER};
use super::OWN_EXE;
use crate::log;
use std::os::windows::process::CommandExt;
use std::process::Command;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Task Manager and Settings keep "disabled" for startup apps: an odd first byte means switched off.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const NAME: &str = "PureFrame";

fn command() -> String {
    format!("\"{}\" --tray", *OWN_EXE)
}

fn run_entry() -> Option<String> {
    Key::read(USER, RUN)?.string(NAME)
}

fn entry_is_ours() -> bool {
    run_entry().is_some_and(|e| e.eq_ignore_ascii_case(&command()))
}

fn disabled_in_windows() -> bool {
    Key::read(USER, APPROVED).and_then(|k| k.raw(NAME)).is_some_and(|(_, b)| b.first().is_some_and(|x| x & 1 == 1))
}

pub fn is_on() -> bool {
    (entry_is_ours() && !disabled_in_windows()) || task_xml().is_some()
}

/// True when the exe was opened straight from a zip or another temporary folder, so it won't be there later.
pub fn running_from_temp() -> bool {
    OWN_EXE.to_lowercase().starts_with(&std::env::temp_dir().to_string_lossy().to_lowercase())
}

/// Switches it on or off. Returns whether it ended up that way.
pub fn set(on: bool) -> bool {
    if on {
        if *ELEVATED && create_task() {
            remove_entry(); // one way of starting is enough
        } else {
            add_entry();
        }
    } else {
        remove_entry();
        if task_xml().is_some() {
            schtasks(&format!("/Delete /TN \"{NAME}\" /F"));
        }
    }
    is_on() == on
}

fn add_entry() {
    if let Some(k) = Key::create(USER, RUN) {
        k.set_string(NAME, &command());
    }
    if let Some(k) = Key::write(USER, APPROVED) {
        k.delete(NAME); // it may have been switched off in Task Manager
    }
}

fn remove_entry() {
    if let Some(k) = Key::write(USER, RUN) {
        k.delete(NAME);
    }
}

/// Points an existing sign-in entry at the exe that's running now. Without this, moving the exe breaks it, and after
/// downloading a new version (its file name is different) Windows would keep starting the old one.
pub fn follow_this_exe() {
    if running_from_temp() || OWN_EXE.is_empty() {
        return;
    }
    if run_entry().is_some() && !entry_is_ours() {
        if let Some(k) = Key::write(USER, RUN) {
            k.set_string(NAME, &command());
        }
        log!("Automatic start now opens this copy of PureFrame.");
    }
    if *ELEVATED && task_xml().is_some_and(|x| !x.to_lowercase().contains(&escape(&OWN_EXE).to_lowercase())) {
        create_task();
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

fn schtasks(args: &str) -> Option<String> {
    const NO_WINDOW: u32 = 0x0800_0000;
    let o = Command::new("schtasks.exe").raw_arg(args).creation_flags(NO_WINDOW).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

fn task_xml() -> Option<String> {
    // Checking for the file first is much cheaper than starting schtasks, but only an admin copy can always see it.
    let root = std::env::var("SystemRoot").unwrap_or_default();
    if let Err(e) = std::fs::metadata(format!(r"{root}\System32\Tasks\{NAME}"))
        && e.kind() == std::io::ErrorKind::NotFound
    {
        return None;
    }
    schtasks(&format!("/Query /TN \"{NAME}\" /XML"))
}

fn create_task() -> bool {
    let user = format!("{}\\{}", std::env::var("USERDOMAIN").unwrap_or_default(), std::env::var("USERNAME").unwrap_or_default());
    let (user, exe) = (escape(&user), escape(&OWN_EXE));
    // Written as XML so it also starts on battery (schtasks' own switches can't turn that off on laptops).
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Starts PureFrame at sign-in.</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{exe}</Command><Arguments>--tray</Arguments></Exec></Actions>
</Task>"#
    );
    // In PureFrame's own folder, not the shared temp folder, so nothing else can swap it before it's read.
    let file = super::DATA_DIR.join("sign-in-task.xml");
    let bytes: Vec<u8> = "\u{feff}".encode_utf16().chain(xml.encode_utf16()).flat_map(|c| c.to_le_bytes()).collect();
    let _ = std::fs::create_dir_all(&*super::DATA_DIR);
    let ok = std::fs::write(&file, bytes).is_ok() && schtasks(&format!("/Create /TN \"{NAME}\" /XML \"{}\" /F", file.display())).is_some();
    let _ = std::fs::remove_file(&file);
    log!("{}", if ok { "PureFrame will start as admin when you sign in." } else { "Couldn't create the sign-in task, using the normal startup entry." });
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How it works without admin rights. Changes this PC's own startup list, so it only runs when asked (CI does).
    #[test]
    #[ignore]
    fn startup_entry_turns_on_and_off_and_notices_task_manager() {
        add_entry();
        assert!(entry_is_ours() && is_on());
        let approved = Key::create(USER, APPROVED).unwrap();
        approved.set_string(NAME, "\u{3}"); // any value whose first byte is odd means "disabled"
        assert!(!is_on());
        add_entry();
        assert!(is_on());
        Key::write(USER, RUN).unwrap().set_string(NAME, "\"C:\\old\\PureFrame.exe\" --tray");
        assert!(!is_on());
        remove_entry();
        assert!(run_entry().is_none());
    }
}
