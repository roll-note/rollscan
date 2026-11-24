//! Convert: RAW files of colour negatives in, positives out. The picture with its tools,
//! the negatives in a strip under it, and a panel with two tabs: the negative shown, and
//! what serves the whole roll.
use std::path::PathBuf;

use gpui_kit::*;

use super::Backend;
use super::status::Status;

pub fn init(_cx: &mut App) {}

/// The Shortcuts dialog's list while Convert is shown: keys, what they do.
pub const SHORTCUTS: &[(&str, &str)] = &[];
pub const SHORTCUTS_HINT: &str = "";

pub struct ConvertView {
    backend: Backend,
    status: Entity<Status>,
    focus_handle: FocusHandle,
}

impl ConvertView {
    pub fn new(
        backend: Backend,
        status: Entity<Status>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        ConvertView {
            backend,
            status,
            focus_handle: cx.focus_handle(),
        }
    }

    /// RAW files dropped on the window, picked, or saved by the latest scan: each taken
    /// in where it lies, the ones that can't be read said so.
    pub fn add_paths(&mut self, paths: Vec<PathBuf>, _window: &mut Window, cx: &mut Context<Self>) {
        let _ = (&self.backend, &self.status, paths);
        cx.notify();
    }
}

impl Focusable for ConvertView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ConvertView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().track_focus(&self.focus_handle).size_full()
    }
}
