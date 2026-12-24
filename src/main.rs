#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() {
    use pureframe::win::control::ELEVATED;
    use pureframe::win::instance::{hand_over, lock, Running, VERSION};
    use pureframe::{app, log};
    use std::time::Duration;

    std::panic::set_hook(Box::new(|p| log!("Fatal error: {p}")));
    let has = |a: &str| std::env::args().any(|x| x == a);
    let (hidden, show, waiting) = (has("--tray"), has("--show"), has("--wait"));

    let args: Vec<String> = std::env::args().collect();
    if let Some(pid) = args.iter().position(|a| a == "--guard").and_then(|i| args.get(i + 1)?.parse().ok()) {
        return pureframe::win::taskbar::guard(pid);
    }

    // After "Restart as admin" the old copy needs a moment to put everything back and close.
    let mut held = lock(Duration::from_secs(if waiting { 60 } else { 0 }));
    if held.is_none() && !waiting {
        match hand_over(!hidden) {
            Running::Shown => return,
            Running::Leaving => held = lock(Duration::from_secs(60)),
            Running::Unreachable => {}
        }
    }
    let Some(_held) = held else {
        log!("Another PureFrame is running and didn't make room.");
        app::message_box("PureFrame is already running and couldn't be reached. Right-click its icon in the tray (behind the ^ arrow next to the clock), choose Exit, then open PureFrame again.");
        return;
    };
    log!("PureFrame {VERSION} started{}.", if *ELEVATED { " as admin" } else { "" });
    app::run(hidden, show, !hidden && !waiting);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("PureFrame only runs on Windows.");
}
