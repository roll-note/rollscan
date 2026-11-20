// On Windows, a release build is a window app: opened from the Start menu, no console
// window comes up behind it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // ...and typed in a terminal (`rollscan scan ...`), it writes to that terminal
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
    std::process::exit(rollscan::cli::run_from_env());
}
