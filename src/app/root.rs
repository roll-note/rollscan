//! The window: its bar (Scan or Convert, the camera and the scanner, Refresh, Shortcuts,
//! Quit), and the side of the app chosen under it.
use std::net::TcpListener;

use crate::app::alert;
use gpui_kit::assets::IconName;
use gpui_kit::base::SelectableText;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IndexPath, Sizable as _, WindowExt as _, h_flex,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::json;

use super::convert::{self, ConvertView};
use super::scan::{self, ScanEvent, ScanView};
use super::status::Status;
use super::tips::Tip as _;
use super::{Backend, instance, prefs, pump};
use crate::session::{Session, State};
use crate::updates::{self, NewVersion};

actions!(rollscan, [ShowShortcuts, Quit]);

const CONTEXT: &str = "Rollscan";

pub fn init(cx: &mut App) {
    let outside_fields = Some("Rollscan && !Input");
    cx.bind_keys([
        // the character typed, whichever keys make it on the keyboard's layout
        KeyBinding::new("?", ShowShortcuts, outside_fields),
        KeyBinding::new(
            if cfg!(target_os = "macos") {
                "cmd-q"
            } else {
                "ctrl-q"
            },
            Quit,
            None,
        ),
    ]);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Scan,
    Convert,
}

impl Mode {
    fn key(self) -> &'static str {
        match self {
            Mode::Scan => "scan",
            Mode::Convert => "convert",
        }
    }
}

pub struct Rollscan {
    backend: Backend,
    status: Entity<Status>,
    mode: Mode,
    scan: Entity<ScanView>,
    convert: Entity<ConvertView>,
    port: Entity<SelectState<Vec<SharedString>>>,
    ports_shown: Vec<SharedString>,
    newer: Option<NewVersion>,
    focus_handle: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

/// Why the app can't be closed now, when it can't: what is under way would be cut short.
fn quit_refused(
    session: &Session,
    convert: &Entity<ConvertView>,
    cx: &App,
) -> Option<&'static str> {
    if !session.quit_allowed() {
        Some(match session.state() {
            State::Scanning | State::WaitingForUser => "Stop the scan first",
            _ => "Wait for the current operation to finish",
        })
    } else if convert.read(cx).busy() {
        Some("Wait for the positives to be done first")
    } else {
        None
    }
}

impl Rollscan {
    pub fn new(
        backend: Backend,
        listener: Option<TcpListener>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let status = cx.new(|cx| Status::new(backend.clone(), window, cx));
        let scan = cx.new(|cx| ScanView::new(backend.clone(), status.clone(), window, cx));
        let convert = cx.new(|cx| ConvertView::new(backend.clone(), status.clone(), window, cx));
        let port = cx.new(|cx| SelectState::new(Vec::new(), None, window, cx));
        let mode = match prefs::get("mode").as_ref().and_then(|m| m.as_str()) {
            Some("convert") => Mode::Convert,
            _ => Mode::Scan,
        };

        let subscriptions = vec![
            cx.observe_in(&status, window, |this, _, window, cx| {
                this.follow_status(window, cx);
            }),
            cx.subscribe_in(
                &scan,
                window,
                |this, _, event: &ScanEvent, window, cx| match event {
                    ScanEvent::OpenConvert => this.show(Mode::Convert, window, cx),
                    ScanEvent::OpenFrame(path) => {
                        this.show(Mode::Convert, window, cx);
                        let path = path.clone();
                        this.convert
                            .update(cx, |convert, cx| convert.show_file(path, window, cx));
                    }
                },
            ),
            cx.subscribe_in(
                &port,
                window,
                |this, _, event: &SelectEvent<Vec<SharedString>>, window, cx| {
                    let SelectEvent::Confirm(Some(port)) = event else {
                        return;
                    };
                    let port = port.to_string();
                    let set = this
                        .backend
                        .run(cx, move |backend| backend.session.set_port(&port));
                    this.after(set, window, cx);
                },
            ),
        ];

        // A second double-click on the app brings this window to the front.
        if let Some(listener) = listener {
            pump(
                window,
                cx,
                move || instance::wait_for_ask(&listener).then_some(()),
                |_: &mut Rollscan, (), window, _| {
                    window.activate_window();
                    true
                },
            );
        }
        // Closing the window quits the app: refused when Quit is.
        let (session, converting) = (backend.session.clone(), convert.clone());
        window.on_window_should_close(cx, move |window, cx| {
            let refused = quit_refused(&session, &converting, cx);
            if let Some(why) = refused {
                alert::warning(why, window, cx);
            }
            refused.is_none()
        });
        // A newer release, said in the bar. Asked once: no answer is nothing to say.
        let log = backend.log.clone();
        cx.spawn(async move |this, cx| {
            let checked = cx.background_spawn(async { updates::check() }).await;
            let newer = checked.unwrap_or_else(|e| {
                log.write(
                    "WARNING",
                    &format!("can't tell whether a newer version is out: {e}"),
                );
                None
            });
            let _ = this.update(cx, |this, cx| {
                this.newer = newer;
                cx.notify();
            });
        })
        .detach();

        let mut root = Rollscan {
            backend,
            status,
            mode,
            scan,
            convert,
            port,
            ports_shown: Vec::new(),
            newer: None,
            focus_handle: cx.focus_handle(),
            _subscriptions: subscriptions,
        };
        root.follow_status(window, cx);
        root.show(mode, window, cx);
        // RollNote's shoots, and the picked one's frames, read once the window is open
        root.status
            .update(cx, |status, cx| status.read_rollnote(cx));
        root
    }

    /// Shows Scan or Convert, with the keyboard on it. The live view runs for Scan only.
    fn show(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        self.mode = mode;
        prefs::set("mode", json!(mode.key()));
        self.scan.update(cx, |scan, cx| {
            scan.set_on_screen(mode == Mode::Scan, window, cx)
        });
        match mode {
            Mode::Scan => self.scan.focus_handle(cx).focus(window, cx),
            Mode::Convert => {
                self.convert.focus_handle(cx).focus(window, cx);
                self.take_scanned(window, cx);
            }
        }
        cx.notify();
    }

    /// The RAW files of the latest scan go to Convert by themselves while it is shown,
    /// during the scan as after it.
    fn take_scanned(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.status.read(cx).snap().scanned_negatives == 0 {
            return;
        }
        let paths = self.backend.session.take_scanned();
        self.convert
            .update(cx, |convert, cx| convert.add_paths(paths, window, cx));
    }

    fn follow_status(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let snap = self.status.read(cx).snap().clone();
        let ports: Vec<SharedString> = snap
            .ports
            .iter()
            .map(|p| SharedString::from(p.device.clone()))
            .collect();
        if ports != self.ports_shown {
            self.ports_shown = ports.clone();
            self.port
                .update(cx, |select, cx| select.set_items(ports, window, cx));
        }
        let connected = snap.arduino.clone().map(SharedString::from);
        self.port.update(cx, |select, cx| match &connected {
            Some(port) => select.set_selected_value(port, window, cx),
            None => select.set_selected_index(None::<IndexPath>, window, cx),
        });
        if self.mode == Mode::Convert {
            self.take_scanned(window, cx);
        }
        cx.notify();
    }

    /// Once something asked of the session is done: what went wrong said, and the
    /// window shows the session as it is now.
    fn after(
        &mut self,
        task: Task<Result<(), SharedString>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let status = self.status.clone();
        cx.spawn_in(window, async move |_, cx| {
            let done = task.await;
            let _ = cx.update(|window, cx| {
                if let Err(e) = done {
                    alert::error(e, window, cx);
                }
                status.update(cx, |status, cx| status.reload(cx));
            });
        })
        .detach();
    }

    fn quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (session, convert) = (self.backend.session.clone(), self.convert.clone());
        if let Some(why) = quit_refused(&session, &convert, cx) {
            return alert::warning(why, window, cx);
        }
        window.open_alert_dialog(cx, move |alert, _, _| {
            let (session, convert) = (session.clone(), convert.clone());
            alert
                .title("Quit Rollscan?")
                .description("This releases the camera and the scanner.")
                .ok_text("Quit")
                .show_cancel(true)
                .on_ok(move |_, window, cx| {
                    // something may have started since the dialog opened
                    match quit_refused(&session, &convert, cx) {
                        Some(why) => alert::warning(why, window, cx),
                        None => cx.quit(),
                    }
                    true
                })
        });
    }

    fn show_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (title, keys) = match self.mode {
            Mode::Scan => ("Keyboard shortcuts: Scan", scan::SHORTCUTS),
            Mode::Convert => ("Keyboard shortcuts: Convert", convert::SHORTCUTS),
        };
        window.open_dialog(cx, move |dialog, _, cx| {
            let rows = keys.iter().enumerate().map(|(i, (keys, what))| {
                h_flex()
                    .items_start()
                    .gap_5()
                    .py_1p5()
                    .child(
                        div()
                            .w(px(130.))
                            .flex_none()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_sm()
                            .child(SelectableText::new(("shortcut-keys", i), *keys)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .child(SelectableText::new(("shortcut-what", i), *what)),
                    )
            });
            dialog
                .title(title)
                .w(px(600.))
                .child(v_flex().children(rows))
        });
    }

    fn camera_chip(&self, cx: &App) -> impl IntoElement {
        let status = self.status.read(cx);
        let snap = status.snap();
        let (state, tip): (SharedString, SharedString) = match (&snap.camera, status.looked()) {
            (Some(model), _) => {
                let untested = if model.contains("X-T5") {
                    ""
                } else {
                    " (untested)"
                };
                (format!("{model}{untested}").into(), model.clone().into())
            }
            (None, false) => ("Looking…".into(), "Looking for the camera".into()),
            (None, true) if !snap.cameras_to_set_up.is_empty() => (
                "Needs setting up".into(),
                snap.cameras_to_set_up.join(", ").into(),
            ),
            (None, true) => (
                "Not found".into(),
                "Connect the camera in tethered USB mode, then Refresh".into(),
            ),
        };
        chip(
            "camera",
            IconName::Camera,
            "Camera",
            snap.camera.is_some(),
            cx,
        )
        .tip(tip)
        .child(
            div()
                .text_color(cx.theme().muted_foreground)
                .child(SelectableText::new("camera-state", state)),
        )
    }

    fn scanner_chip(&self, cx: &App) -> impl IntoElement {
        let snap = self.status.read(cx).snap();
        let placeholder = if snap.ports.is_empty() {
            "Not found"
        } else {
            "Not connected"
        };
        chip(
            "scanner",
            IconName::Usb,
            "Scanner",
            snap.arduino.is_some(),
            cx,
        )
        .child(
            div().w(px(150.)).child(
                Select::new(&self.port)
                    .small()
                    .appearance(false)
                    .placeholder(placeholder)
                    .disabled(snap.ports.is_empty() || !snap.idle()),
            ),
        )
    }
}

/// A device in the bar: its name, lit when connected.
fn chip(id: &'static str, icon: IconName, name: &'static str, on: bool, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    h_flex()
        .id(id)
        .gap_2()
        .px_3()
        .h_full()
        .text_sm()
        .child(
            Icon::new(icon)
                .small()
                .text_color(if on { theme.success } else { theme.warning }),
        )
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .child(SelectableText::new(name, name)),
        )
}

impl Focusable for Rollscan {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Rollscan {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // photo editors set their panels small: every rem-sized text and space follows
        window.set_rem_size(cx.theme().font_size);
        let theme = cx.theme();
        let status = self.status.read(cx);
        let can_refresh = status.snap().idle() && !status.refreshing();
        let mode = self.mode;
        // the window's identity and its two sides at the left, as a photo editor's
        // modules; the devices and the app's own buttons at the right
        let devices = h_flex()
            .h(px(32.))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .child(self.camera_chip(cx))
            .child(div().w(px(1.)).h(px(18.)).bg(theme.border))
            .child(self.scanner_chip(cx))
            .child(div().w(px(1.)).h(px(18.)).bg(theme.border))
            .child(
                Button::new("refresh")
                    .ghost()
                    .small()
                    .mx_0p5()
                    .icon(IconName::RefreshCw)
                    .label("Refresh")
                    .disabled(!can_refresh)
                    .tip("Look for the camera and the scanner again (R)")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.status
                            .update(cx, |status, cx| status.refresh(window, cx))
                    })),
            );
        let bar = h_flex()
            .h(px(52.))
            .flex_none()
            .gap_4()
            .px_4()
            .bg(theme.title_bar)
            .border_b_1()
            .border_color(theme.title_bar_border)
            .child(
                h_flex()
                    .gap_2p5()
                    .pr_2()
                    .child(
                        img(ImageSource::Image(std::sync::Arc::new(Image::from_bytes(
                            ImageFormat::Png,
                            include_bytes!("../../icons/32x32.png").to_vec(),
                        ))))
                        .size(px(20.)),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(SelectableText::new("app-name", "Rollscan")),
                    ),
            )
            .child(
                TabBar::new("mode")
                    .underline()
                    .selected_index(match mode {
                        Mode::Scan => 0,
                        Mode::Convert => 1,
                    })
                    .child(Tab::new().label("Scan"))
                    .child(Tab::new().label("Convert"))
                    .on_click(cx.listener(|this, picked: &usize, window, cx| {
                        let mode = if *picked == 1 {
                            Mode::Convert
                        } else {
                            Mode::Scan
                        };
                        this.show(mode, window, cx);
                    })),
            )
            .child(div().flex_1())
            .child(devices)
            .when_some(self.newer.clone(), |bar, newer| {
                bar.child(
                    Button::new("new-version")
                        .small()
                        .icon(IconName::Download)
                        .label(format!("Version {} is out", newer.version))
                        .tip("Opens the download page in your browser")
                        .on_click(move |_, _, cx| cx.open_url(&newer.url)),
                )
            })
            .child(
                Button::new("shortcuts")
                    .ghost()
                    .small()
                    .icon(IconName::Keyboard)
                    .label("Shortcuts")
                    .tip("Every keyboard shortcut of the view shown (?)")
                    .on_click(cx.listener(|this, _, window, cx| this.show_shortcuts(window, cx))),
            )
            .child(
                Button::new("quit")
                    .ghost()
                    .small()
                    .icon(IconName::Power)
                    .label("Quit")
                    .tip("Releases the camera and the scanner")
                    .on_click(cx.listener(|this, _, window, cx| this.quit(window, cx))),
            );

        let shown: AnyView = match mode {
            Mode::Scan => self.scan.clone().into(),
            Mode::Convert => self.convert.clone().into(),
        };
        let bare = mode == Mode::Convert && self.convert.read(cx).picture_only();
        v_flex()
            .id("rollscan")
            .key_context(CONTEXT)
            .track_focus(&self.focus_handle)
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .on_action(
                cx.listener(|this, _: &ShowShortcuts, window, cx| this.show_shortcuts(window, cx)),
            )
            .on_action(cx.listener(|this, _: &Quit, window, cx| this.quit(window, cx)))
            // RAW files dropped anywhere on the window go to Convert
            .drag_over::<ExternalPaths>(|style, _, _, cx| {
                style.border_2().border_color(cx.theme().primary)
            })
            .on_drop(cx.listener(|this, dropped: &ExternalPaths, window, cx| {
                this.show(Mode::Convert, window, cx);
                let paths = dropped.paths().to_vec();
                this.convert
                    .update(cx, |convert, cx| convert.add_paths(paths, window, cx));
            }))
            // the picture alone in Convert takes the whole window
            .when(!bare, |root| root.child(bar))
            .child(div().flex_1().min_h_0().child(shown))
    }
}
