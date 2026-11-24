//! Scan: what is being scanned and where it goes (left), the picture with the film's
//! controls under it (middle), the scan itself and what it did (right).
use gpui_kit::*;

use super::Backend;
use super::status::Status;

pub fn init(_cx: &mut App) {}

/// The Shortcuts dialog's list while Scan is shown: keys, what they do.
pub const SHORTCUTS: &[(&str, &str)] = &[];
pub const SHORTCUTS_HINT: &str = "";

pub enum ScanEvent {
    /// Show Convert, with the RAW files of this scan.
    OpenConvert,
}

pub struct ScanView {
    backend: Backend,
    status: Entity<Status>,
    focus_handle: FocusHandle,
}

impl EventEmitter<ScanEvent> for ScanView {}

impl ScanView {
    pub fn new(
        backend: Backend,
        status: Entity<Status>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&status, |_, _, cx| cx.notify()).detach();
        ScanView {
            backend,
            status,
            focus_handle: cx.focus_handle(),
        }
    }
}

impl Focusable for ScanView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ScanView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _ = &self.backend;
        div()
            .track_focus(&self.focus_handle)
            .size_full()
            .child(format!("{:?}", self.status.read(cx).snap().state))
    }
}
