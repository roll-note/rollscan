//! The app's window, drawn with GPUI: Scan and Convert, over the Session and the Darkroom,
//! called directly from the window's code.
//!
//! What may take a while (the hardware, a conversion) runs off the window's thread
//! (`Backend::run`); what goes on without end (the session's events, the live view) runs
//! on a thread of its own and hands each result to the window (`pump`).
mod alert;
mod assets;
mod convert;
mod instance;
mod panels;
mod picture;
mod pixels;
mod prefs;
mod root;
mod scan;
mod status;
mod theme;
mod tips;

use std::path::Path;
use std::sync::Arc;

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;

use crate::darkroom::Darkroom;
use crate::log::Log;
use crate::rollnote::{self, RollNote};
use crate::session::{Devices, Refused, Session};
use crate::settings::{SettingsStore, config_dir};
use crate::{Error, raw};

pub use instance::DEFAULT_PORT;

/// What the window works with: the scanner, the negatives being converted, the log.
#[derive(Clone)]
pub struct Backend {
    pub session: Arc<Session>,
    pub darkroom: Arc<Darkroom>,
    pub log: Arc<Log>,
}

impl Backend {
    /// Runs `work` off the window's thread. Its answer, or what went wrong in words fit to
    /// show (and written to the log when it is not the user's doing).
    pub fn run<T: Send + 'static>(
        &self,
        cx: &App,
        work: impl FnOnce(&Backend) -> Result<T, Refused> + Send + 'static,
    ) -> Task<Result<T, SharedString>> {
        let backend = self.clone();
        cx.background_spawn(async move {
            work(&backend).map_err(|refused| {
                if let Refused::Failed(e) = &refused
                    && !matches!(e, Error::Invalid(_))
                {
                    backend.log.write("ERROR", &e.to_string());
                }
                refused.to_string().into()
            })
        })
    }
}

/// Runs `produce` again and again on a thread of its own, and hands what it makes to
/// `deliver` on the window's thread, until `deliver` says no more (false) or the view is
/// gone. `produce` may wait (for an event, for a frame); `None` hands over nothing and
/// asks again. One result at a time is in flight: a slow window is never queued up to.
pub fn pump<V: 'static, T: Send + 'static>(
    window: &mut Window,
    cx: &mut Context<V>,
    mut produce: impl FnMut() -> Option<T> + Send + 'static,
    mut deliver: impl FnMut(&mut V, T, &mut Window, &mut Context<V>) -> bool + 'static,
) {
    let (sender, receiver) = async_channel::bounded(1);
    std::thread::spawn(move || {
        loop {
            if let Some(made) = produce()
                && sender.send_blocking(made).is_err()
            {
                break; // the window let go: nobody to make it for
            }
            if sender.is_closed() {
                break;
            }
        }
    });
    cx.spawn_in(window, async move |view, cx| {
        while let Ok(made) = receiver.recv().await {
            let more = view.update_in(cx, |view, window, cx| deliver(view, made, window, cx));
            if !more.unwrap_or(false) {
                break;
            }
        }
    })
    .detach();
}

/// The scanner as it is plugged into this computer, with the user's settings.
pub fn default_session() -> Arc<Session> {
    let config = config_dir();
    Session::new(
        SettingsStore::new(config.join("settings.json")),
        config.join("calibration.json"),
        Devices::real(),
        Arc::new(RollNote::new(config.clone(), rollnote::base_url())),
    )
}

/// The tests' simulated scanner, with settings and a calibration of its own in a folder
/// that goes with the app: the user's are left alone.
#[cfg(feature = "simulated")]
pub fn simulated_session() -> Arc<Session> {
    use crate::devices::Port;
    use crate::testing::rig::{Rig, RigSpec};

    let dir = std::env::temp_dir().join(format!("rollscan-simulated-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let rig = Rig::new(RigSpec {
        live: true,
        n_frames: 36,
        // one frame the detector can't find, and one blank, for the scan to pause on
        undetectable: &[6],
        blank: &[3],
        ..Default::default()
    });
    let port = Port {
        device: "/dev/ttyACM0".into(),
        description: "Arduino Uno (simulated)".into(),
        is_arduino: true,
    };
    // its scans go there too, not into the user's pictures
    let store = SettingsStore::new(dir.join("settings.json"));
    let out_dir = serde_json::json!({ "out_dir": dir.join("scans") });
    let _ = store.update(out_dir.as_object().expect("an object"));
    let session = Session::new(
        store,
        dir.join("calibration.json"),
        rig.devices(true, vec![port]),
        Arc::new(RollNote::new(dir.clone(), rollnote::base_url())),
    );
    std::mem::forget(rig); // the simulated scanner lasts as long as the app
    session
}

/// Opens the app in its window, or brings the one already open to the front. The exit
/// code.
pub fn run(port: u16, log_path: Option<&Path>, make_session: fn() -> Arc<Session>) -> i32 {
    if instance::show_running(port) {
        return 0; // a second double-click: the first app comes to the front instead
    }
    let log = Arc::new(Log::to(log_path));
    log.catch_panics();
    let Some(listener) = instance::listen(port, &log) else {
        return 1;
    };
    log.write("INFO", "rollscan app started");
    let backend = Backend {
        session: make_session(),
        darkroom: Arc::new(Darkroom::new(raw::load)),
        log,
    };
    {
        // Looking for the camera and the Arduino takes a few seconds: the window opens
        // meanwhile, and is told when they are found.
        let backend = backend.clone();
        std::thread::spawn(move || {
            if let Err(e) = backend.session.refresh() {
                // the window shows what's missing; never fail to start
                backend
                    .log
                    .write("WARNING", &format!("first device check failed: {e}"));
            }
        });
    }
    let leaving = backend.session.clone();
    gpui_kit::application()
        .with_assets(assets::Icons)
        .run(move |cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            theme::init(cx);
            alert::init(cx);
            root::init(cx);
            scan::init(cx);
            convert::init(cx);
            panels::init(cx);
            // A scan under way stops after its frame; the camera and the Arduino are let go.
            let session = backend.session.clone();
            cx.on_app_quit(move |_| {
                session.close();
                async {}
            })
            .detach();
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(1360.), px(900.)), cx)),
                window_min_size: Some(size(px(900.), px(600.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Rollscan".into()),
                    ..Default::default()
                }),
                app_id: Some("rollscan".into()),
                ..Default::default()
            };
            let opened = gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| root::Rollscan::new(backend.clone(), listener, window, cx))
            });
            if let Err(e) = opened {
                eprintln!("Can't open the app's window: {e}");
                backend
                    .log
                    .write("ERROR", &format!("can't open the window: {e}"));
                cx.quit();
            }
            cx.on_window_closed(|cx, _| cx.quit()).detach();
        });
    leaving.close(); // where the platform returns from its loop rather than exiting
    0
}
