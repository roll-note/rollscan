//! The app's own window: the page the local server serves, shown without a browser.
use std::path::Path;
use std::sync::Arc;

use tauri::{Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::server::{self, HOST, Log, Shell};

const WINDOW: &str = "main";

/// Opens the app in its window and serves it until it is quit. The exit code.
pub fn run(port: u16, log_path: Option<&Path>) -> i32 {
    if server::is_running(port) {
        // already running (a second double-click): just show it again
        server::show_running(port);
        return 0;
    }
    let log = Arc::new(Log::to(log_path));
    log.catch_panics();
    let Some(listener) = server::listen(port, &log) else {
        return 1;
    };
    let session = server::default_session();

    let (serving, closing, leaving) = (session.clone(), session.clone(), session.clone());
    let server_log = log.clone();
    let built = tauri::Builder::default()
        .setup(move |app| {
            let (to_quit, to_show) = (app.handle().clone(), app.handle().clone());
            let shell = Shell {
                quit: Arc::new(move || to_quit.exit(0)),
                show: Arc::new(move || {
                    if let Some(window) = to_show.get_webview_window(WINDOW) {
                        let _ = window.unminimize();
                        let _ = window.show();
                        let _ = window.set_focus();
                    }
                }),
            };
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                if let Err(e) = server::serve(listener, serving, server_log.clone(), shell) {
                    server_log.write("ERROR", &format!("the server stopped: {e}"));
                }
                handle.exit(0); // Ctrl-C in a terminal, or the server gave up: no page left to show
            });
            let url = format!("http://{HOST}:{port}/")
                .parse()
                .expect("a valid URL");
            WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::External(url))
                .title("Rollscan")
                .inner_size(1360.0, 900.0)
                .min_inner_size(900.0, 600.0)
                .build()?;
            Ok(())
        })
        .on_window_event(move |window, event| {
            // Closing the window quits the app, so it is refused while a scan is running,
            // as the page's Quit button is.
            if let WindowEvent::CloseRequested { api, .. } = event
                && !closing.quit_allowed()
            {
                api.prevent_close();
                if let Some(webview) = window.get_webview_window(WINDOW) {
                    let _ = webview.eval("alert('Stop the scan first')");
                }
            }
            // Files dragged from the file manager reach the window, not the page: the page is
            // told where they are, and asks the app to read them there.
            if let WindowEvent::DragDrop(drag) = event
                && let Some(webview) = window.get_webview_window(WINDOW)
            {
                let _ = webview.eval(dropped_script(drag));
            }
        })
        .build(tauri::generate_context!());
    let app = match built {
        Ok(app) => app,
        Err(e) => {
            eprintln!("Can't open the app's window: {e}");
            log.write("ERROR", &format!("can't open the window: {e}"));
            return 1;
        }
    };
    app.run(move |_, event| {
        if let RunEvent::Exit = event {
            leaving.close();
        }
    });
    0
}

/// What the page is told of files dragged over the window, or dropped on it.
fn dropped_script(drag: &tauri::DragDropEvent) -> String {
    let call = match drag {
        tauri::DragDropEvent::Enter { .. } | tauri::DragDropEvent::Over { .. } => {
            "rollscanDragging(true)".to_string()
        }
        tauri::DragDropEvent::Drop { paths, .. } => {
            let paths: Vec<String> = paths
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect();
            // a list of strings in JSON is one in JavaScript too
            format!("rollscanDropped({})", serde_json::json!(paths))
        }
        _ => "rollscanDragging(false)".to_string(),
    };
    format!("window.rollscanDragging && {call}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::{DragDropEvent, PhysicalPosition};

    #[test]
    fn the_page_is_told_of_files_dragged_and_dropped_whatever_their_names() {
        let position = PhysicalPosition::new(0.0, 0.0);
        let paths = vec!["/pictures/it's \"mine\"/DSCF0001.RAF".into()];
        assert_eq!(
            dropped_script(&DragDropEvent::Drop { paths, position }),
            r#"window.rollscanDragging && rollscanDropped(["/pictures/it's \"mine\"/DSCF0001.RAF"])"#
        );
        assert_eq!(
            dropped_script(&DragDropEvent::Over { position }),
            "window.rollscanDragging && rollscanDragging(true)"
        );
        assert_eq!(
            dropped_script(&DragDropEvent::Leave),
            "window.rollscanDragging && rollscanDragging(false)"
        );
    }
}
