//! The app's web server: a small HTTP API over the Session, plus the page itself.
//!
//! Listens on 127.0.0.1 only: the app moves hardware and writes files, and has no login.
use std::convert::Infallible;
use std::fs::File;
use std::future::IntoFuture;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, SystemTime};

use axum::body::Body;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path as InPath, Query, Request, State};
use axum::http::{HeaderValue, StatusCode, Uri, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use tokio::sync::{OnceCell, mpsc, watch};

use crate::darkroom::{Darkroom, Recipe};
use crate::session::{Devices, Refused, Session, iso_utc};
use crate::settings::{SettingsStore, config_dir, expand_user, home};
use crate::updates::{self, NewVersion};
use crate::{Error, folders, process, raw};

pub const HOST: Ipv4Addr = Ipv4Addr::LOCALHOST;
pub const ALLOWED_HOSTS: [&str; 2] = ["127.0.0.1", "localhost"];
pub const DEFAULT_PORT: u16 = 8765;
/// Quit must not wait for open tabs' live-update connections.
pub const SHUTDOWN_GRACE: Duration = Duration::from_secs(2);
const QUIT_DELAY: Duration = Duration::from_millis(300); // let the answer reach the page first
const KEEP_ALIVE: Duration = Duration::from_secs(15);
const MAX_POLL: f64 = 30.0;
/// The biggest RAW file the page may hand over to convert.
const MAX_RAW: usize = 512 * 1024 * 1024;

/// The page, built into the program.
const PAGE: [(&str, &str, &[u8]); 7] = [
    (
        "index.html",
        "text/html; charset=utf-8",
        include_bytes!("../ui/index.html"),
    ),
    (
        "app.js",
        "text/javascript; charset=utf-8",
        include_bytes!("../ui/app.js"),
    ),
    (
        "style.css",
        "text/css; charset=utf-8",
        include_bytes!("../ui/style.css"),
    ),
    (
        "tokens.css",
        "text/css; charset=utf-8",
        include_bytes!("../ui/tokens.css"),
    ),
    (
        "fonts/geist-latin-wght-normal.woff2",
        "font/woff2",
        include_bytes!("../ui/fonts/geist-latin-wght-normal.woff2"),
    ),
    (
        "fonts/geist-mono-latin-wght-normal.woff2",
        "font/woff2",
        include_bytes!("../ui/fonts/geist-mono-latin-wght-normal.woff2"),
    ),
    (
        "fonts/OFL-Geist.txt",
        "text/plain; charset=utf-8",
        include_bytes!("../ui/fonts/OFL-Geist.txt"),
    ),
];

/// The app's log file: a line when it starts, and what went wrong when something does.
pub struct Log(Option<Mutex<File>>);

impl Log {
    /// Appends to `path`, or goes nowhere without one (or if the file can't be opened).
    pub fn to(path: Option<&Path>) -> Log {
        let open = |path: &Path| {
            std::fs::create_dir_all(path.parent()?).ok()?;
            File::options().create(true).append(true).open(path).ok()
        };
        Log(path.and_then(open).map(Mutex::new))
    }

    /// From here on, a bug that stops a thread is written down before it does.
    pub fn catch_panics(self: &Arc<Self>) {
        let (log, usual) = (self.clone(), std::panic::take_hook());
        std::panic::set_hook(Box::new(move |panic| {
            log.write("ERROR", &panic.to_string().replace('\n', " "));
            usual(panic);
        }));
    }

    pub fn write(&self, level: &str, message: &str) {
        if let Some(file) = &self.0 {
            let mut file = file
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let _ = writeln!(
                file,
                "{} {level} rollscan: {message}",
                iso_utc(SystemTime::now())
            );
        }
    }
}

/// `~/.local/state/rollscan/app.log`, `~/Library/Logs/rollscan.log` on macOS, or
/// `%APPDATA%\rollscan\app.log` on Windows, next to the settings: `%LOCALAPPDATA%\Rollscan`
/// is where the app itself is installed.
pub fn default_log_path() -> PathBuf {
    if cfg!(windows) {
        config_dir().join("app.log")
    } else if cfg!(target_os = "macos") {
        home().join("Library").join("Logs").join("rollscan.log")
    } else {
        home()
            .join(".local")
            .join("state")
            .join("rollscan")
            .join("app.log")
    }
}

#[derive(Clone)]
struct App {
    session: Arc<Session>,
    shell: Shell,
    log: Arc<Log>,
    darkroom: Arc<Darkroom>,
    /// A newer released version, once Forgejo has been asked.
    newer: Arc<OnceCell<Option<NewVersion>>>,
}

/// What surrounds the page: the app's window, or nothing when the page is in a browser.
#[derive(Clone)]
pub struct Shell {
    /// Ends the app, once the page has had its answer to Quit.
    pub quit: Arc<dyn Fn() + Send + Sync>,
    /// Brings the app in front of the user: a second launch asks the running app for this.
    pub show: Arc<dyn Fn() + Send + Sync>,
}

impl Shell {
    pub fn none() -> Shell {
        Shell {
            quit: Arc::new(|| {}),
            show: Arc::new(|| {}),
        }
    }
}

/// One event as a line of the live-update stream.
pub fn format_sse(event: &Value) -> String {
    format!("id: {}\ndata: {event}\n\n", event["id"])
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

/// The host of a URL or of a Host header, lowercase, without the port.
fn hostname(value: &str) -> String {
    let authority = value.split_once("//").map_or(value, |(_, rest)| rest);
    let authority = authority.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let host = match host.strip_prefix('[') {
        Some(ipv6) => ipv6.split(']').next().unwrap_or(""),
        None => host.split(':').next().unwrap_or(""),
    };
    host.to_lowercase()
}

/// Listening on 127.0.0.1 keeps other computers out, but any web page open in the
/// browser could still send requests here (or reach it through DNS rebinding).
/// Only the app's own page, served from this machine, may use it.
async fn same_machine_only(request: Request, next: Next) -> Response {
    let from_here = {
        let header = |name| request.headers().get(name).and_then(|v| v.to_str().ok());
        let allowed = |value: &str| ALLOWED_HOSTS.contains(&hostname(value).as_str());
        allowed(header(header::HOST).unwrap_or("")) && header(header::ORIGIN).is_none_or(allowed)
    };
    if !from_here {
        return error(
            StatusCode::FORBIDDEN,
            "Requests from other sites are not allowed",
        );
    }
    next.run(request).await
}

impl App {
    /// What went wrong, as the page shows it.
    fn refusal(&self, refused: Refused) -> Response {
        match refused {
            Refused::Busy(message) | Refused::NotAvailable(message) => {
                error(StatusCode::CONFLICT, &message)
            }
            Refused::Failed(Error::Invalid(message)) => error(StatusCode::BAD_REQUEST, &message),
            Refused::Failed(e) => {
                self.log.write("ERROR", &e.to_string());
                error(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string())
            }
        }
    }

    /// Runs something that may take a while off the server's own threads; answers with
    /// what it returns, or with what went wrong.
    async fn answer<F>(self, work: F) -> Response
    where
        F: FnOnce(&App) -> Result<Value, Refused> + Send + 'static,
    {
        let done = tokio::task::spawn_blocking(move || match work(&self) {
            Ok(value) => Json(value).into_response(),
            Err(refused) => self.refusal(refused),
        });
        done.await.unwrap_or_else(|_| {
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Something went wrong in the app",
            )
        })
    }

    /// A newer released version. Forgejo is asked the first time only: the answer holds
    /// until the app is quit, and None stands for "can't tell" too.
    async fn newer_version(&self) -> Option<NewVersion> {
        let log = self.log.clone();
        let ask = || async move {
            let checked = tokio::task::spawn_blocking(move || {
                updates::check().unwrap_or_else(|e| {
                    log.write(
                        "WARNING",
                        &format!("can't tell whether a newer version is out: {e}"),
                    );
                    None
                })
            });
            checked.await.unwrap_or(None)
        };
        self.newer.get_or_init(ask).await.clone()
    }

    /// Does something to the session, then answers with its new state.
    async fn act<F>(self, action: F) -> Response
    where
        F: FnOnce(&Arc<Session>) -> Result<(), Refused> + Send + 'static,
    {
        self.answer(move |app| action(&app.session).map(|()| app.session.snapshot()))
            .await
    }
}

async fn put_settings(
    State(app): State<App>,
    Json(mut changes): Json<Map<String, Value>>,
) -> Response {
    app.act(move |session| {
        if let Some(out_dir) = changes.get("out_dir") {
            let typed = out_dir
                .as_str()
                .map_or_else(|| out_dir.to_string(), String::from);
            changes.insert("out_dir".into(), json!(expand_user(typed.trim())));
        }
        let port = changes.remove("port").filter(|port| !port.is_null());
        if !changes.is_empty() {
            session.store.update(&changes)?;
        }
        match port {
            Some(port) => session.set_port(port.as_str().unwrap_or(&port.to_string())),
            None => Ok(()),
        }
    })
    .await
}

async fn set_port(State(app): State<App>, Json(body): Json<Value>) -> Response {
    app.act(move |session| session.set_port(body["port"].as_str().unwrap_or("")))
        .await
}

async fn move_film(State(app): State<App>, Json(body): Json<Value>) -> Response {
    app.act(move |session| {
        let direction = body["direction"].as_i64().unwrap_or(0);
        match body["mm"].as_f64() {
            Some(mm) => session.move_film_mm(mm, direction),
            None => session.move_film(body["size"].as_str().unwrap_or(""), direction),
        }
    })
    .await
}

/// `{"area": [x0, x1, y0, y1]}` to measure the film's base in that part of the picture (a
/// gap picked by hand), `{"area": null}` in the whole of it (a blank frame).
async fn measure_film_base(State(app): State<App>, Json(body): Json<Value>) -> Response {
    let area = body["area"].as_array().and_then(|area| {
        let at = |i: usize| area.get(i)?.as_u64().map(|v| v as usize);
        Some((at(0)?, at(1)?, at(2)?, at(3)?))
    });
    if area.is_none() && !body["area"].is_null() {
        return error(StatusCode::BAD_REQUEST, "area: four whole numbers, or null");
    }
    app.act(move |session| session.measure_film_base(area))
        .await
}

async fn image(State(app): State<App>) -> Response {
    match app.session.latest_jpeg() {
        Some(jpeg) => (
            [
                (header::CONTENT_TYPE, "image/jpeg"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            jpeg.to_vec(),
        )
            .into_response(),
        None => error(StatusCode::NOT_FOUND, "No picture yet"),
    }
}

#[derive(Deserialize)]
struct After {
    after: Option<u64>,
    timeout: Option<f64>,
}

async fn poll(State(app): State<App>, Query(query): Query<After>) -> Response {
    let timeout = Duration::from_secs_f64(query.timeout.unwrap_or(10.0).clamp(0.0, MAX_POLL));
    app.answer(move |app| {
        Ok(json!(
            app.session.events_after(query.after.unwrap_or(0), timeout)
        ))
    })
    .await
}

/// The live view's next frame: the camera's JPEG, with its number (`X-Seq`) and what was
/// found in it (`X-Overlay`, JSON). 204 when none came in time; 404 when the camera has no
/// live view. `X-Live-State` says whether more are coming.
async fn live_frame(State(app): State<App>, Query(query): Query<After>) -> Response {
    let timeout = Duration::from_secs_f64(query.timeout.unwrap_or(2.0).clamp(0.0, MAX_POLL));
    let after = query.after.unwrap_or(0);
    let done = tokio::task::spawn_blocking(move || {
        let shot = match app.session.live_frame(after, timeout) {
            Ok(shot) => shot,
            Err(Refused::NotAvailable(message)) => return error(StatusCode::NOT_FOUND, &message),
            Err(refused) => return app.refusal(refused),
        };
        let mut response = match shot.frame {
            Some((seq, jpeg, overlay)) => {
                let mut response =
                    ([(header::CONTENT_TYPE, "image/jpeg")], jpeg.to_vec()).into_response();
                let headers = response.headers_mut();
                headers.insert("x-seq", seq.into());
                // serde_json writes anything outside ASCII as it is: there is none in here
                if let Ok(overlay) = HeaderValue::from_str(&overlay.to_string()) {
                    headers.insert("x-overlay", overlay);
                }
                response
            }
            None => StatusCode::NO_CONTENT.into_response(),
        };
        let headers = response.headers_mut();
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        headers.insert("x-live-state", HeaderValue::from_static(shot.state));
        let reason: String = shot
            .reason
            .unwrap_or_default()
            .chars()
            .filter(|c| c.is_ascii_graphic() || *c == ' ')
            .collect();
        if let (false, Ok(reason)) = (reason.is_empty(), HeaderValue::from_str(&reason)) {
            headers.insert("x-live-reason", reason);
        }
        response
    });
    done.await.unwrap_or_else(|_| {
        error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Something went wrong in the app",
        )
    })
}

/// The lines of a live-update stream, as they come.
struct Lines(mpsc::Receiver<String>);

impl futures_core::Stream for Lines {
    type Item = Result<String, Infallible>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.0.poll_recv(cx).map(|line| line.map(Ok))
    }
}

async fn events(State(app): State<App>, Query(query): Query<After>) -> Response {
    let (lines, stream) = mpsc::channel(8);
    // Waiting for events blocks, so each open page gets a thread. It ends when the page goes.
    std::thread::spawn(move || {
        let mut last = query.after.unwrap_or(0);
        loop {
            let batch = app.session.events_after(last, KEEP_ALIVE);
            let mut text = if batch.is_empty() {
                ": keep-alive\n\n".to_string()
            } else {
                String::new()
            };
            for event in &batch {
                last = event["id"].as_u64().unwrap_or(last);
                text += &format_sse(event);
            }
            if lines.blocking_send(text).is_err() {
                break;
            }
        }
    });
    let headers = [
        (header::CONTENT_TYPE, "text/event-stream"),
        (header::CACHE_CONTROL, "no-store"),
    ];
    (headers, Body::from_stream(Lines(stream))).into_response()
}

#[derive(Deserialize)]
struct Folder {
    path: Option<String>,
}

async fn list_folders(State(app): State<App>, Query(query): Query<Folder>) -> Response {
    app.answer(move |app| {
        let mut path = match &query.path {
            Some(path) if !path.is_empty() => expand_user(path.trim()),
            _ => PathBuf::from(app.session.store.load().out_dir),
        };
        while !path.exists() && path.pop() {} // start from the closest folder that exists
        Ok(folders::list_folders(&path)?)
    })
    .await
}

async fn create_folder(State(app): State<App>, Json(body): Json<Value>) -> Response {
    app.answer(move |_| {
        let (Some(path), Some(name)) = (body["path"].as_str(), body["name"].as_str()) else {
            return Err(
                Error::Invalid("a folder and a name for the new one are needed".into()).into(),
            );
        };
        let new = folders::create_folder(&expand_user(path.trim()), name)?;
        Ok(folders::list_folders(new.parent().unwrap_or(&new))?)
    })
    .await
}

async fn open_folder(State(app): State<App>) -> Response {
    app.answer(|app| {
        let out = expand_user(&app.session.store.load().out_dir);
        std::fs::create_dir_all(&out).map_err(Error::Io)?;
        let argv = folders::open_command(&out.to_string_lossy(), std::env::consts::OS);
        process::command(&argv[0])
            .args(&argv[1..])
            .spawn()
            .map_err(Error::Io)?;
        Ok(json!({ "opened": out }))
    })
    .await
}

/// The newer version (`{version, url}`), or null when there is none.
async fn new_version(State(app): State<App>) -> Response {
    Json(app.newer_version().await).into_response()
}

/// Opens the newer version's download page in the browser.
async fn open_new_version(State(app): State<App>) -> Response {
    let Some(newer) = app.newer_version().await else {
        return error(StatusCode::NOT_FOUND, "No newer version is out");
    };
    app.answer(move |_| {
        let argv = folders::open_command(&newer.url, std::env::consts::OS);
        process::command(&argv[0])
            .args(&argv[1..])
            .spawn()
            .map_err(Error::Io)?;
        Ok(json!({ "opened": newer.url }))
    })
    .await
}

#[derive(Deserialize)]
struct Named {
    name: Option<String>,
}

/// A RAW file to convert: its content is the request's, its name is in the address.
async fn add_negative(
    State(app): State<App>,
    Query(query): Query<Named>,
    content: Bytes,
) -> Response {
    app.answer(move |app| {
        Ok(app
            .darkroom
            .add(query.name.as_deref().unwrap_or(""), &content)?)
    })
    .await
}

/// `{"path": "..."}`: a RAW file dropped on the app's window, read where it lies.
async fn add_negative_at(State(app): State<App>, Json(body): Json<Value>) -> Response {
    app.answer(move |app| {
        let path = body["path"]
            .as_str()
            .ok_or_else(|| Error::Invalid("path: where the file is".into()))?;
        Ok(app.darkroom.add_path(&expand_user(path.trim()))?)
    })
    .await
}

/// The RAW files the latest scan of negatives saved, each handed over once: where they
/// lie, for the page to take them in as dropped files are.
async fn take_scanned(State(app): State<App>) -> Response {
    let paths: Vec<_> = app
        .session
        .take_scanned()
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    Json(json!(paths)).into_response()
}

async fn remove_negative(State(app): State<App>, InPath(id): InPath<u64>) -> Response {
    app.answer(move |app| Ok(app.darkroom.remove(id)?)).await
}

/// The negative as it was shot, small: a JPEG.
async fn show_negative(State(app): State<App>, InPath(id): InPath<u64>) -> Response {
    let work = app.clone();
    match tokio::task::spawn_blocking(move || work.darkroom.negative_jpeg(id)).await {
        Ok(Ok(jpeg)) => (
            [
                (header::CONTENT_TYPE, "image/jpeg"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            jpeg,
        )
            .into_response(),
        Ok(Err(e)) => app.refusal(e.into()),
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Something went wrong in the app",
        ),
    }
}

/// The positive as the recipe makes it, small: a JPEG, with what the conversion found in
/// the `X-Report` header.
async fn preview_negative(
    State(app): State<App>,
    InPath(id): InPath<u64>,
    Json(recipe): Json<Recipe>,
) -> Response {
    let work = app.clone();
    let done = tokio::task::spawn_blocking(move || work.darkroom.preview(id, &recipe)).await;
    match done {
        Ok(Ok((jpeg, report))) => {
            let report = HeaderValue::from_str(&report.to_string())
                .unwrap_or_else(|_| HeaderValue::from_static("{}"));
            let mut response = (
                [
                    (header::CONTENT_TYPE, "image/jpeg"),
                    (header::CACHE_CONTROL, "no-store"),
                ],
                jpeg,
            )
                .into_response();
            response.headers_mut().insert("X-Report", report);
            response
        }
        Ok(Err(e)) => app.refusal(e.into()),
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Something went wrong in the app",
        ),
    }
}

/// Converts the whole file and saves the positive where the scans go.
async fn save_negative(
    State(app): State<App>,
    InPath(id): InPath<u64>,
    Json(recipe): Json<Recipe>,
) -> Response {
    app.answer(move |app| {
        let folder = expand_user(&app.session.store.load().out_dir);
        Ok(app.darkroom.save(id, &recipe, Path::new(&folder))?)
    })
    .await
}

/// `{"recipe": ..., "greys": [[x0, x1, y0, y1], ...]}`: areas of the negative that were
/// grey in the scene, to solve the layers' contrasts from.
#[derive(Deserialize)]
struct Greys {
    recipe: Recipe,
    greys: Vec<[usize; 4]>,
}

async fn negative_layers(
    State(app): State<App>,
    InPath(id): InPath<u64>,
    Json(body): Json<Greys>,
) -> Response {
    app.answer(move |app| Ok(app.darkroom.layers_from(id, &body.recipe, &body.greys)?))
        .await
}

/// `{"recipe": ..., "area": [x0, x1, y0, y1]}`: an area to come out grey in the mid-tones.
#[derive(Deserialize)]
struct Grey {
    recipe: Recipe,
    area: [usize; 4],
}

async fn negative_neutral(
    State(app): State<App>,
    InPath(id): InPath<u64>,
    Json(body): Json<Grey>,
) -> Response {
    app.answer(move |app| Ok(app.darkroom.neutral(id, &body.recipe, body.area)?))
        .await
}

async fn quit(State(app): State<App>) -> Response {
    if !app.session.quit_allowed() {
        return error(StatusCode::CONFLICT, "Stop the scan first");
    }
    tokio::spawn(async move {
        tokio::time::sleep(QUIT_DELAY).await;
        let _ = tokio::task::spawn_blocking(move || (app.shell.quit)()).await;
    });
    Json(json!({ "quitting": true })).into_response()
}

async fn show(State(app): State<App>) -> Response {
    (app.shell.show)();
    Json(json!({ "shown": true })).into_response()
}

async fn page(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    match PAGE.iter().find(|(name, ..)| *name == path) {
        Some(&(_, kind, content)) => (
            [
                (header::CONTENT_TYPE, kind),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            content,
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, "Not Found").into_response(),
    }
}

pub fn create_app(session: Arc<Session>, shell: Shell, log: Arc<Log>) -> Router {
    let app = App {
        session,
        shell,
        log,
        darkroom: Arc::new(Darkroom::new(
            std::env::temp_dir().join(format!("rollscan-negatives-{}", std::process::id())),
            raw::load,
        )),
        newer: Arc::new(OnceCell::new()),
    };
    let start = |operation: &'static str| {
        post(move |State(app): State<App>| app.act(move |session| session.start(operation)))
    };
    Router::new()
        .route(
            "/api/ping",
            get(|| async { Json(json!({ "app": "rollscan" })) }),
        )
        .route(
            "/api/state",
            get(|State(app): State<App>| app.act(|_| Ok(()))),
        )
        .route("/api/settings", put(put_settings))
        .route(
            "/api/refresh",
            post(|State(app): State<App>| app.act(|session| session.refresh())),
        )
        .route(
            "/api/camera/set-up",
            post(|State(app): State<App>| app.act(|session| session.set_up_camera())),
        )
        .route("/api/port", post(set_port))
        .route(
            "/api/film-base",
            post(measure_film_base)
                .delete(|State(app): State<App>| app.act(|session| session.forget_film_base())),
        )
        .route("/api/calibrate", start("calibrate"))
        .route("/api/test-shot", start("test_shot"))
        .route("/api/transport-test", start("transport_test"))
        .route("/api/scan/start", start("scan"))
        .route(
            "/api/scan/stop",
            post(|State(app): State<App>| app.act(|session| session.stop())),
        )
        .route(
            "/api/scan/shoot",
            post(|State(app): State<App>| app.act(|session| session.shoot())),
        )
        .route("/api/move", post(move_film))
        .route("/api/image.jpg", get(image))
        .route("/api/live/frame", get(live_frame))
        .route("/api/events/poll", get(poll))
        .route("/api/events", get(events))
        .route("/api/folders", get(list_folders).post(create_folder))
        .route("/api/open-folder", post(open_folder))
        .route("/api/new-version", get(new_version))
        .route("/api/new-version/open", post(open_new_version))
        .route(
            "/api/negatives",
            get(|State(app): State<App>| async move { Json(app.darkroom.list()) })
                .post(add_negative)
                .layer(DefaultBodyLimit::max(MAX_RAW)),
        )
        .route("/api/negatives/path", post(add_negative_at))
        .route("/api/negatives/scanned", post(take_scanned))
        .route("/api/negatives/{id}", delete(remove_negative))
        .route("/api/negatives/{id}/negative.jpg", get(show_negative))
        .route("/api/negatives/{id}/preview", post(preview_negative))
        .route("/api/negatives/{id}/save", post(save_negative))
        .route("/api/negatives/{id}/layers", post(negative_layers))
        .route("/api/negatives/{id}/neutral", post(negative_neutral))
        .route("/api/quit", post(quit))
        .route("/api/show", post(show))
        .fallback(get(page))
        .layer(middleware::from_fn(same_machine_only))
        .with_state(app)
}

// ---------------------------------------------------------------------- running it

/// One request to an app on this machine; what it answered, headers and all.
fn ask(port: u16, method: &str, path: &str) -> std::io::Result<String> {
    let wait = Duration::from_millis(500);
    let mut stream = TcpStream::connect_timeout(&SocketAddr::from((HOST, port)), wait)?;
    stream.set_read_timeout(Some(wait))?;
    stream.set_write_timeout(Some(wait))?;
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: {HOST}:{port}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer)?;
    Ok(answer)
}

/// Is the app already answering on this port?
pub fn is_running(port: u16) -> bool {
    let Ok(answer) = ask(port, "GET", "/api/ping") else {
        return false;
    };
    let body = answer
        .find('{')
        .zip(answer.rfind('}'))
        .map(|(start, end)| &answer[start..=end]);
    body.and_then(|body| serde_json::from_str::<Value>(body).ok())
        .is_some_and(|v| v["app"] == "rollscan")
}

/// Asks the app running on this port to come in front of the user.
pub fn show_running(port: u16) {
    let _ = ask(port, "POST", "/api/show");
}

pub fn default_session() -> Arc<Session> {
    let config = config_dir();
    Session::new(
        SettingsStore::new(config.join("settings.json")),
        config.join("calibration.json"),
        Devices::real(),
    )
}

/// The app's port, open on this machine only. None (after saying why) if it can't be had.
pub fn listen(port: u16, log: &Log) -> Option<TcpListener> {
    TcpListener::bind((HOST, port))
        .inspect_err(|e| {
            eprintln!("Can't start the app on http://{HOST}:{port}/: {e}");
            log.write("ERROR", &format!("can't listen on port {port}: {e}"));
        })
        .ok()
}

/// Serves the app on `listener` until Quit is pressed in the page, or Ctrl-C.
pub fn serve(
    listener: TcpListener,
    session: Arc<Session>,
    log: Arc<Log>,
    shell: Shell,
) -> std::io::Result<()> {
    log.write(
        "INFO",
        &format!("rollscan app on http://{}/", listener.local_addr()?),
    );
    {
        // Looking for the camera and the Arduino takes a few seconds: the page is served
        // meanwhile, and is told when they are found.
        let (session, log) = (session.clone(), log.clone());
        std::thread::spawn(move || {
            if let Err(e) = session.refresh() {
                // the page shows what's missing; never fail to start
                log.write("WARNING", &format!("first device check failed: {e}"));
            }
        });
    }
    let (quit, quitting) = watch::channel(false);
    let end = {
        let (session, quit_shell) = (session.clone(), shell.quit.clone());
        Arc::new(move || {
            session.close();
            let _ = quit.send(true);
            quit_shell();
        })
    };
    let app = create_app(
        session,
        Shell {
            quit: end,
            show: shell.show,
        },
        log,
    );
    async fn stop_asked(mut quitting: watch::Receiver<bool>) {
        tokio::select! {
            _ = quitting.wait_for(|&quit| quit) => {}
            _ = tokio::signal::ctrl_c() => {}
        }
    }
    listener.set_nonblocking(true)?;
    tokio::runtime::Builder::new_multi_thread().enable_all().build()?.block_on(async {
        let listener = tokio::net::TcpListener::from_std(listener)?;
        let server = axum::serve(listener, app).with_graceful_shutdown(stop_asked(quitting.clone())).into_future();
        tokio::select! {
            served = server => served,
            _ = async { stop_asked(quitting).await; tokio::time::sleep(SHUTDOWN_GRACE).await } => Ok(()),
        }
    })
}

/// What `run` needs from the outside world, so tests can stand in for it.
pub struct Launch<'a> {
    pub is_running: &'a (dyn Fn(u16) -> bool + Sync),
    pub make_session: &'a (dyn Fn() -> Arc<Session> + Sync),
}

impl Launch<'_> {
    pub const REAL: Launch<'static> = Launch {
        is_running: &is_running,
        make_session: &default_session,
    };
}

/// Serves the app's page to a browser on this machine until it is quit. The exit code.
/// (The app's own window does the same and shows the page itself: see window.rs.)
pub fn run(port: u16, log_path: Option<&Path>, launch: &Launch) -> i32 {
    let url = format!("http://{HOST}:{port}/");
    if (launch.is_running)(port) {
        println!("Rollscan is already running: open {url} in your browser.");
        return 0;
    }
    let log = Arc::new(Log::to(log_path));
    log.catch_panics();
    let Some(listener) = listen(port, &log) else {
        return 1;
    };
    let session = (launch.make_session)();
    println!("Rollscan is running: open {url} in your browser. Ctrl-C stops it.");
    let served = serve(listener, session.clone(), log.clone(), Shell::none());
    session.close();
    match served {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("The app stopped: {e}");
            log.write("ERROR", &format!("the server stopped: {e}"));
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use axum::http::{Method, Request as HttpRequest};
    use tower::ServiceExt;

    use super::*;
    use crate::session::State as Scanner;
    use crate::session::tests::{Setup, scan_session, session_with, strip_of, wait_for};
    use crate::testing::rig::{Rig, RigSpec};
    use crate::testing::tmp_dir;

    struct Client {
        app: Router,
        session: Arc<Session>,
        quits: Arc<AtomicU32>,
        runtime: tokio::runtime::Runtime,
    }

    struct Answer {
        status: u16,
        headers: axum::http::HeaderMap,
        content_type: String,
        body: Vec<u8>,
    }

    impl Answer {
        fn json(&self) -> Value {
            serde_json::from_slice(&self.body)
                .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&self.body)))
        }
    }

    impl Client {
        fn new(session: Arc<Session>) -> Client {
            let quits = Arc::new(AtomicU32::new(0));
            let counted = quits.clone();
            let on_quit = Arc::new(move || {
                counted.fetch_add(1, Ordering::SeqCst);
            });
            let shell = Shell {
                quit: on_quit,
                show: Arc::new(|| {}),
            };
            let app = create_app(session.clone(), shell, Arc::new(Log::to(None)));
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .unwrap();
            Client {
                app,
                session,
                quits,
                runtime,
            }
        }

        fn send(
            &self,
            method: Method,
            path: &str,
            body: Option<Value>,
            headers: &[(&str, &str)],
        ) -> Answer {
            let mut request = HttpRequest::builder().method(method).uri(path);
            if !headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("host"))
            {
                request = request.header("Host", "127.0.0.1:8765");
            }
            for (name, value) in headers {
                request = request.header(*name, *value);
            }
            let body = match body {
                Some(json) => {
                    request = request.header("Content-Type", "application/json");
                    Body::from(json.to_string())
                }
                None => Body::empty(),
            };
            self.runtime.block_on(async {
                let response = self
                    .app
                    .clone()
                    .oneshot(request.body(body).unwrap())
                    .await
                    .unwrap();
                let content_type = response
                    .headers()
                    .get("content-type")
                    .map(|v| v.to_str().unwrap().to_string());
                Answer {
                    status: response.status().as_u16(),
                    headers: response.headers().clone(),
                    content_type: content_type.unwrap_or_default(),
                    body: axum::body::to_bytes(response.into_body(), usize::MAX)
                        .await
                        .unwrap()
                        .to_vec(),
                }
            })
        }

        fn get(&self, path: &str) -> Answer {
            self.send(Method::GET, path, None, &[])
        }

        fn post(&self, path: &str) -> Answer {
            self.send(Method::POST, path, None, &[])
        }

        fn post_json(&self, path: &str, body: Value) -> Answer {
            self.send(Method::POST, path, Some(body), &[])
        }
    }

    fn client() -> (Client, Rig) {
        let rig = Rig::new(RigSpec::default());
        (Client::new(session_with(&rig, Setup::default()).0), rig)
    }

    fn client_without_camera() -> (Client, Rig) {
        let rig = Rig::new(RigSpec::default());
        (
            Client::new(
                session_with(
                    &rig,
                    Setup {
                        camera: false,
                        ..Default::default()
                    },
                )
                .0,
            ),
            rig,
        )
    }

    impl Answer {
        fn header(&self, name: &str) -> &str {
            self.headers.get(name).map_or("", |v| v.to_str().unwrap())
        }
    }

    #[test]
    fn live_view_frames_come_with_what_was_found_in_them() {
        let rig = Rig::new(RigSpec {
            live: true,
            ..Default::default()
        });
        let client = Client::new(session_with(&rig, Setup::default()).0);
        assert_eq!(client.get("/api/state").json()["live"], true);

        let frame = client.get("/api/live/frame");
        assert_eq!(
            (frame.status, frame.content_type.as_str()),
            (200, "image/jpeg")
        );
        assert!(frame.body.starts_with(&[0xFF, 0xD8]));
        assert_eq!(frame.header("cache-control"), "no-store");
        assert_eq!(frame.header("x-live-state"), "running");
        let overlay: Value = serde_json::from_str(frame.header("x-overlay")).unwrap();
        assert_eq!((&overlay["w"], &overlay["h"]), (&json!(1024), &json!(768)));
        assert_eq!(overlay["status"], "ok");
        assert_eq!(overlay["gaps"].as_array().unwrap().len(), 2);

        // nothing newer than the one just given
        let seq = frame.header("x-seq");
        let none = client.get(&format!("/api/live/frame?after={seq}&timeout=0.05"));
        assert_eq!((none.status, none.header("x-live-state")), (204, "running"));
        assert!(none.body.is_empty());
    }

    #[test]
    fn a_camera_without_live_view_has_no_frames_to_give() {
        let (client, _rig) = client();
        assert_eq!(client.get("/api/state").json()["live"], false);
        let answer = client.get("/api/live/frame");
        assert_eq!(answer.status, 404);
        assert_eq!(answer.json()["error"], "The camera has no live view");
    }

    #[test]
    fn ping() {
        let answer = client().0.get("/api/ping");
        assert_eq!(
            (answer.status, answer.json()),
            (200, json!({ "app": "rollscan" }))
        );
        assert_eq!(answer.content_type, "application/json");
    }

    #[test]
    fn state_snapshot() {
        let state = client().0.get("/api/state").json();
        assert_eq!(
            (&state["state"], &state["arduino"]),
            (&json!("idle"), &json!("/dev/ttyACM0"))
        );
        assert_eq!(state["settings"]["format"], "35mm");
    }

    #[test]
    fn settings_put_validates() {
        let (client, _) = client();
        let put = |changes| client.send(Method::PUT, "/api/settings", Some(changes), &[]);
        assert_eq!(
            put(json!({ "film": "120" })).json()["settings"]["frame"],
            "6x45"
        );
        let refused = put(json!({ "frame": "panoramic" }));
        assert_eq!(refused.status, 400);
        assert_eq!(
            refused.json(),
            json!({ "error": "'panoramic' is not a frame size for '120' film" })
        );
        let folder = put(json!({ "out_dir": " ~/somewhere ", "name": "trip" })).json();
        assert_eq!(
            folder["settings"]["out_dir"],
            json!(home().join("somewhere"))
        );
        assert_eq!(folder["settings"]["name"], "trip");
        assert_eq!(put(json!({ "zoom": 2 })).status, 400);
    }

    #[test]
    fn port_can_be_set_through_the_settings_or_its_own_route() {
        let (client, _) = client();
        let put = client.send(
            Method::PUT,
            "/api/settings",
            Some(json!({ "port": "/dev/ttyACM0", "frames": 12 })),
            &[],
        );
        assert_eq!(
            (put.status, &put.json()["settings"]["port"]),
            (200, &json!("/dev/ttyACM0"))
        );
        assert_eq!(put.json()["settings"]["frames"], 12);
        let posted = client.post_json("/api/port", json!({ "port": "/dev/ttyACM0" }));
        assert_eq!(
            (posted.status, &posted.json()["arduino"]),
            (200, &json!("/dev/ttyACM0"))
        );
        assert_eq!(
            client.post("/api/refresh").json()["arduino"],
            "/dev/ttyACM0"
        );
    }

    #[test]
    fn negatives_are_taken_in_through_the_page_and_refused_when_they_are_not_raw_files() {
        let (client, _) = client();
        assert_eq!(client.get("/api/negatives").json(), json!([]));
        // whatever is sent is the file: this one is no RAW file
        let refused = client.post_json("/api/negatives?name=notes.raf", json!({ "not": "raw" }));
        assert_eq!(refused.status, 400);
        let why = refused.json()["error"].as_str().unwrap().to_string();
        assert!(
            why.starts_with("Can't read notes.raf as a RAW file"),
            "{why}"
        );
        let nowhere = client.post_json("/api/negatives/path", json!({ "path": "/no/such.RAF" }));
        assert_eq!(nowhere.status, 400);
        assert!(
            nowhere.json()["error"]
                .as_str()
                .unwrap()
                .contains("such.RAF")
        );
        assert_eq!(
            client.post_json("/api/negatives/path", json!({})).status,
            400
        );
        assert_eq!(client.get("/api/negatives").json(), json!([]));
        for (method, path, body) in [
            (
                Method::POST,
                "/api/negatives/7/preview",
                json!({ "clip": 0.1 }),
            ),
            (
                Method::POST,
                "/api/negatives/7/save",
                json!({ "clip": 0.1 }),
            ),
            (
                Method::POST,
                "/api/negatives/7/layers",
                json!({ "recipe": {}, "greys": [[0, 10, 0, 10]] }),
            ),
            (
                Method::POST,
                "/api/negatives/7/neutral",
                json!({ "recipe": {}, "area": [0, 10, 0, 10] }),
            ),
        ] {
            let gone = client.send(method, path, Some(body), &[]);
            assert_eq!(gone.status, 400, "{path}");
            assert!(
                gone.json()["error"]
                    .as_str()
                    .unwrap()
                    .contains("add its file again")
            );
        }
        assert_eq!(client.get("/api/negatives/7/negative.jpg").status, 400);
        assert_eq!(
            client
                .send(Method::DELETE, "/api/negatives/7", None, &[])
                .status,
            400
        );
    }

    #[test]
    fn the_raw_files_a_scan_saved_are_handed_to_the_convert_tab_once() {
        let rig = strip_of(3, &[]);
        let client = Client::new(scan_session(&rig, 3));
        assert_eq!(client.post("/api/negatives/scanned").json(), json!([]));
        assert_eq!(client.post("/api/scan/start").status, 200);
        wait_for(&client.session, Scanner::Idle);
        assert_eq!(client.get("/api/state").json()["scanned_negatives"], 3);
        let taken = client.post("/api/negatives/scanned").json();
        let names: Vec<_> = taken
            .as_array()
            .unwrap()
            .iter()
            .map(|path| {
                Path::new(path.as_str().unwrap())
                    .file_name()
                    .unwrap()
                    .to_owned()
            })
            .collect();
        assert_eq!(names, ["roll_01.RAF", "roll_02.RAF", "roll_03.RAF"]);
        assert_eq!(client.get("/api/state").json()["scanned_negatives"], 0);
        assert_eq!(client.post("/api/negatives/scanned").json(), json!([]));
    }

    #[test]
    fn transport_test_without_camera() {
        let (client, rig) = client_without_camera();
        assert_eq!(client.post("/api/transport-test").status, 200);
        wait_for(&client.session, Scanner::Idle);
        assert_eq!(rig.state().moves, [20, -20]);
    }

    #[test]
    fn test_shot_without_camera_is_409_with_reason() {
        let answer = client_without_camera().0.post("/api/test-shot");
        assert_eq!(answer.status, 409);
        assert_eq!(
            answer.json(),
            json!({ "error": "Connect the camera, then press Refresh" })
        );
    }

    #[test]
    fn film_base_is_measured_where_the_page_says_and_forgotten_when_told() {
        let (client, _rig) = client();
        let gap = json!({ "area": [900, 920, 200, 560] }); // right of the frame
        assert_eq!(client.post_json("/api/film-base", gap).status, 200);
        wait_for(&client.session, Scanner::Idle);
        let measured = client.get("/api/state").json()["measured_base"].clone();
        assert!((measured["level"].as_f64().unwrap() - 0.9).abs() < 0.01);
        let nonsense = client.post_json("/api/film-base", json!({ "area": "the gap" }));
        assert_eq!(nonsense.status, 400);
        let forgotten = client.send(Method::DELETE, "/api/film-base", None, &[]);
        assert_eq!(forgotten.json()["measured_base"], Value::Null);
        // the whole picture, when it is no blank frame: said, and nothing kept
        assert_eq!(
            client
                .post_json("/api/film-base", json!({ "area": null }))
                .status,
            200
        );
        wait_for(&client.session, Scanner::Idle);
        let state = client.get("/api/state").json();
        assert_eq!(state["measured_base"], Value::Null);
        assert!(
            state["message"]
                .as_str()
                .unwrap()
                .contains("not a blank frame")
        );
    }

    #[test]
    fn second_operation_while_busy_is_refused() {
        let rig = strip_of(3, &[1]);
        let client = Client::new(scan_session(&rig, 3));
        assert_eq!(client.post("/api/scan/start").json()["state"], "scanning");
        wait_for(&client.session, Scanner::WaitingForUser);
        assert_eq!(client.post("/api/transport-test").status, 409);
        assert_eq!(client.get("/api/state").json()["waiting"]["n"], 2);
        assert_eq!(client.post("/api/scan/shoot").status, 200);
        wait_for(&client.session, Scanner::Idle);
        assert_eq!(rig.state().captured.len(), 3);
        assert_eq!(client.post("/api/scan/shoot").status, 409);
    }

    #[test]
    fn quit_during_scan_is_refused() {
        let rig = strip_of(3, &[1]);
        let client = Client::new(scan_session(&rig, 3));
        client.post("/api/scan/start");
        wait_for(&client.session, Scanner::WaitingForUser);
        let refused = client.post("/api/quit");
        assert_eq!(
            (refused.status, refused.json()),
            (409, json!({ "error": "Stop the scan first" }))
        );
        client.post("/api/scan/stop");
        wait_for(&client.session, Scanner::Idle);
        let quitting = client.post("/api/quit");
        assert_eq!(
            (quitting.status, quitting.json()),
            (200, json!({ "quitting": true }))
        );
        assert_eq!(client.quits.load(Ordering::SeqCst), 0); // not before the answer is on its way
        std::thread::sleep(QUIT_DELAY * 3);
        assert_eq!(client.quits.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn events_after_scan() {
        let rig = strip_of(2, &[]);
        let client = Client::new(scan_session(&rig, 2));
        assert_eq!(client.get("/api/image.jpg").status, 404);
        client.post("/api/scan/start");
        wait_for(&client.session, Scanner::Idle);
        let events = client.get("/api/events/poll?after=0&timeout=0").json();
        let frames: Vec<&Value> = events
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["type"] == "frame")
            .collect();
        assert_eq!(frames.iter().map(|e| &e["n"]).collect::<Vec<_>>(), [1, 2]);
        let last = events.as_array().unwrap().last().unwrap()["id"]
            .as_u64()
            .unwrap();
        assert_eq!(
            client
                .get(&format!("/api/events/poll?after={last}&timeout=0.05"))
                .json(),
            json!([])
        );
        let image = client.get("/api/image.jpg?v=2");
        assert_eq!(
            (image.status, image.content_type.as_str(), &image.body[..2]),
            (200, "image/jpeg", &[0xff, 0xd8][..])
        );
    }

    #[test]
    fn move_endpoint() {
        let (client, rig) = client();
        assert_eq!(
            client
                .post_json("/api/move", json!({ "size": "small", "direction": -1 }))
                .status,
            200
        );
        assert_eq!(rig.state().moves, [-50, 30]); // 20 back: further back, then forwards again
        assert_eq!(
            client
                .post_json("/api/move", json!({ "mm": 2, "direction": 1 }))
                .status,
            200
        );
        assert_eq!(rig.state().moves, [-50, 30, 86]);
        assert_eq!(
            client
                .post_json("/api/move", json!({ "mm": -2, "direction": 1 }))
                .status,
            409
        );
        assert_eq!(
            client
                .post_json("/api/move", json!({ "size": "huge", "direction": 1 }))
                .status,
            409
        );
        assert_eq!(
            client
                .post_json("/api/move", json!({ "size": "small" }))
                .status,
            409
        );
    }

    #[test]
    fn folder_browser() {
        let (client, _) = client();
        let dir = dunce::canonicalize(tmp_dir()).unwrap();
        std::fs::create_dir(dir.join("scans")).unwrap();
        // forward slashes: Windows reads them, and a URL can't hold a backslash
        let url_path = dir.display().to_string().replace('\\', "/");
        let listing = client.get(&format!("/api/folders?path={url_path}")).json();
        assert_eq!(
            listing,
            json!({ "path": dir, "parent": dir.parent(), "folders": ["scans"], "roots": [] })
        );
        let created = client
            .post_json("/api/folders", json!({ "path": dir, "name": "roll42" }))
            .json();
        assert_eq!(created["folders"], json!(["roll42", "scans"]));
        assert_eq!(
            client
                .post_json("/api/folders", json!({ "path": dir, "name": "a/b" }))
                .status,
            400
        );
        // with no folder asked for: the scans folder, or the closest one above it that exists
        let default = client.get("/api/folders").json();
        let out_dir = PathBuf::from(client.session.store.load().out_dir);
        assert_eq!(
            default["path"],
            json!(std::fs::canonicalize(out_dir.parent().unwrap()).unwrap())
        );
    }

    #[test]
    fn events_are_written_as_a_stream_the_page_can_read() {
        let event = json!({ "id": 3, "type": "log", "text": "hi" });
        assert_eq!(
            format_sse(&event),
            "id: 3\ndata: {\"id\":3,\"text\":\"hi\",\"type\":\"log\"}\n\n"
        );
    }

    #[test]
    fn page_is_served() {
        let (client, _) = client();
        let page = client.get("/");
        assert_eq!(
            (page.status, page.content_type.as_str()),
            (200, "text/html; charset=utf-8")
        );
        assert!(String::from_utf8(page.body).unwrap().contains("Rollscan"));
        for (path, kind) in [
            ("/index.html", "text/html; charset=utf-8"),
            ("/app.js", "text/javascript; charset=utf-8"),
            ("/style.css", "text/css; charset=utf-8"),
            ("/tokens.css", "text/css; charset=utf-8"),
            ("/fonts/geist-latin-wght-normal.woff2", "font/woff2"),
            ("/fonts/geist-mono-latin-wght-normal.woff2", "font/woff2"),
        ] {
            let file = client.get(path);
            assert_eq!(
                (file.status, file.content_type.as_str()),
                (200, kind),
                "{path}"
            );
            assert!(!file.body.is_empty());
        }
        assert_eq!(client.get("/nothing.html").status, 404);
        assert_eq!(client.get("/api/nothing").status, 404);
    }

    #[test]
    fn every_file_the_page_asks_for_is_built_in() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui");
        let mut on_disk = Vec::new();
        for folder in [dir.clone(), dir.join("fonts")] {
            for entry in std::fs::read_dir(folder)
                .unwrap()
                .flatten()
                .filter(|e| e.path().is_file())
            {
                on_disk.push(
                    entry
                        .path()
                        .strip_prefix(&dir)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
        on_disk.sort();
        let mut built_in: Vec<&str> = PAGE.iter().map(|(name, ..)| *name).collect();
        built_in.sort();
        assert_eq!(built_in, on_disk);
    }

    #[test]
    fn foreign_origin_refused() {
        let (client, rig) = client();
        let answer = client.send(
            Method::POST,
            "/api/transport-test",
            None,
            &[("Origin", "http://evil.example")],
        );
        assert_eq!(answer.status, 403);
        assert_eq!(
            answer.json(),
            json!({ "error": "Requests from other sites are not allowed" })
        );
        assert!(rig.state().moves.is_empty());
        assert_eq!(
            client
                .send(Method::GET, "/", None, &[("Origin", "null")])
                .status,
            403
        );
    }

    #[test]
    fn foreign_host_refused() {
        let (client, _) = client();
        for host in [
            "evil.example:8765",
            "127.0.0.1.evil.example",
            "192.168.1.20:8765",
            "",
        ] {
            assert_eq!(
                client
                    .send(Method::GET, "/api/state", None, &[("Host", host)])
                    .status,
                403,
                "{host}"
            );
        }
        assert_eq!(
            client
                .send(Method::GET, "/api/state", None, &[("Host", "LOCALHOST")])
                .status,
            200
        );
    }

    #[test]
    fn page_origin_allowed() {
        let (client, _) = client();
        let answer = client.send(
            Method::POST,
            "/api/transport-test",
            None,
            &[("Origin", "http://localhost:8765")],
        );
        assert_eq!(answer.status, 200);
        wait_for(&client.session, Scanner::Idle);
    }

    #[test]
    fn hostnames() {
        for (value, host) in [
            ("127.0.0.1:8765", "127.0.0.1"),
            ("http://LocalHost:8765/page?x=1", "localhost"),
            ("https://user@evil.example", "evil.example"),
            ("[::1]:8765", "::1"),
            ("null", "null"),
            ("", ""),
        ] {
            assert_eq!(hostname(value), host, "{value}");
        }
    }

    #[test]
    fn second_launch_does_not_start_a_second_app() {
        let launch = Launch {
            is_running: &|_| true,
            make_session: &|| panic!("a second app must not be started"),
        };
        let log = tmp_dir().join("app.log");
        assert_eq!(run(8765, Some(&log), &launch), 0);
        assert!(!log.exists());
    }

    #[test]
    fn a_running_app_can_be_asked_to_show_itself() {
        let (mut client, _) = client();
        let shown = Arc::new(AtomicU32::new(0));
        let counted = shown.clone();
        let show = Arc::new(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        });
        client.app = create_app(
            client.session.clone(),
            Shell {
                quit: Arc::new(|| {}),
                show,
            },
            Arc::new(Log::to(None)),
        );
        assert_eq!(client.post("/api/show").json(), json!({ "shown": true }));
        assert_eq!(shown.load(Ordering::SeqCst), 1);
        assert_eq!(
            client
                .send(
                    Method::POST,
                    "/api/show",
                    None,
                    &[("Origin", "http://evil.example")]
                )
                .status,
            403
        );
        assert_eq!(shown.load(Ordering::SeqCst), 1);
    }

    /// One request over a real connection; the answer up to and including `until`.
    fn over_tcp(port: u16, request: &str, until: &str) -> String {
        let mut stream = TcpStream::connect((HOST, port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        write!(
            stream,
            "{request} HTTP/1.1\r\nHost: {HOST}:{port}\r\nContent-Length: 0\r\n\r\n"
        )
        .unwrap();
        let mut answer = Vec::new();
        let mut byte = [0];
        while !String::from_utf8_lossy(&answer).contains(until)
            && stream.read(&mut byte).is_ok_and(|n| n == 1)
        {
            answer.push(byte[0]);
        }
        std::mem::forget(stream); // left open, like a page that is still showing
        String::from_utf8_lossy(&answer).into_owned()
    }

    #[test]
    fn serves_on_this_machine_only_and_quit_does_not_wait_for_open_pages() {
        let rig = Rig::new(RigSpec::default());
        let dir = tmp_dir();
        let listener = TcpListener::bind((HOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        assert!(!is_running(port));

        let session = session_with(&rig, Setup::default()).0;
        let log = dir.join("logs").join("app.log");
        let started = std::time::Instant::now();
        let same_session = || session.clone();
        let launch = Launch {
            is_running: &is_running,
            make_session: &same_session,
        };
        std::thread::scope(|scope| {
            let app = scope.spawn(|| run(port, Some(&log), &launch));
            while !is_running(port) {
                assert!(
                    started.elapsed() < Duration::from_secs(10),
                    "the app never answered"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
            let listening = TcpStream::connect((HOST, port))
                .unwrap()
                .peer_addr()
                .unwrap();
            assert!(listening.ip().is_loopback());
            // a page with its live updates open
            let stream = over_tcp(port, "GET /api/events?after=0", "id: 1\ndata: {");
            assert!(stream.starts_with("HTTP/1.1 200 OK"), "{stream}");
            assert!(
                stream.contains("text/event-stream") && stream.contains("id: 1\ndata: {"),
                "{stream}"
            );
            let quit_at = std::time::Instant::now();
            assert!(over_tcp(port, "POST /api/quit", "quitting").contains("200 OK"));
            assert_eq!(app.join().unwrap(), 0);
            assert!(
                quit_at.elapsed() < SHUTDOWN_GRACE + Duration::from_secs(2),
                "{:?}",
                quit_at.elapsed()
            );
        });
        assert!(!is_running(port));
        let logged = std::fs::read_to_string(&log).unwrap();
        let started = format!("INFO rollscan: rollscan app on http://127.0.0.1:{port}/\n");
        assert!(logged.contains(&started), "{logged}");
    }
}
