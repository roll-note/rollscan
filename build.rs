// On Windows, the app's icon (in Explorer, on the taskbar, in the Start menu) is part of
// the .exe. GPUI adds its own manifest; nothing is added for the other systems.
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=icons/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let icon = root.join("icons").join("icon.ico");
    // Forward slashes: a backslash starts an escape in a resource file's strings.
    let icon = icon.to_string_lossy().replace('\\', "/");
    let rc = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("rollscan.rc");
    std::fs::write(&rc, format!("1 ICON \"{icon}\"\n")).unwrap();
    // Required: a build without the icon fails, rather than ship an .exe without it.
    embed_resource::compile(&rc, embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
