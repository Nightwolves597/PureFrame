//! Puts the icon, the version and the manifest into the exe.

fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut r = winresource::WindowsResource::new();
    r.set_icon("assets/app.ico")
        .set_manifest_file("assets/app.manifest")
        .set("ProductName", "PureFrame")
        .set("FileDescription", "PureFrame")
        .set("LegalCopyright", "Copyright (c) 2026 Ali Waheed. MIT License.");
    if cfg!(unix) {
        r.set_windres_path("x86_64-w64-mingw32-windres").set_ar_path("x86_64-w64-mingw32-ar");
    }
    r.compile().expect("couldn't add the icon and manifest");
}
