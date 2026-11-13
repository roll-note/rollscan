"""The app's web server: a small HTTP API over the Session, plus the page itself.

Listens on 127.0.0.1 only: the app moves hardware and writes files, and has no login.
"""
import json
import logging
import sys
import threading
import time
import urllib.request
import webbrowser
from pathlib import Path
from typing import Callable

import uvicorn
from urllib.parse import urlsplit

from fastapi import Body, FastAPI, Query, Request
from fastapi.responses import JSONResponse, Response, StreamingResponse
from fastapi.staticfiles import StaticFiles

from film_scanner.app import folders
from film_scanner.app.session import Busy, NotAvailable, Session
from film_scanner.settings import is_wsl

STATIC = Path(__file__).with_name("static")
HOST = "127.0.0.1"
ALLOWED_HOSTS = ("127.0.0.1", "localhost")
DEFAULT_PORT = 8765
log = logging.getLogger("film_scanner.app")


def format_sse(event: dict) -> str:
    return f"id: {event['id']}\ndata: {json.dumps(event)}\n\n"


def _error(status: int, message: str) -> JSONResponse:
    return JSONResponse({"error": message}, status_code=status)


def _hostname(value: str) -> str:
    return (urlsplit(value if "//" in value else f"//{value}").hostname or "").lower()


def create_app(session: Session, on_quit: Callable[[], None],
               allowed_hosts: tuple[str, ...] = ALLOWED_HOSTS) -> FastAPI:
    app = FastAPI(title="Film Scanner", docs_url=None, redoc_url=None, openapi_url=None)
    wsl = is_wsl()

    @app.middleware("http")
    async def same_machine_only(request: Request, call_next):
        # Listening on 127.0.0.1 keeps other computers out, but any web page open in the
        # browser could still send requests here (or reach it through DNS rebinding).
        # Only the app's own page, served from this machine, may use it.
        host = _hostname(request.headers.get("host", ""))
        origin = request.headers.get("origin")
        if host not in allowed_hosts or (origin is not None and _hostname(origin) not in allowed_hosts):
            return _error(403, "Requests from other sites are not allowed")
        return await call_next(request)

    @app.exception_handler(Busy)
    async def _busy(request, exc):
        return _error(409, str(exc))

    @app.exception_handler(NotAvailable)
    async def _unavailable(request, exc):
        return _error(409, str(exc))

    @app.exception_handler(ValueError)
    async def _invalid(request, exc):
        return _error(400, str(exc))

    @app.get("/api/ping")
    def ping():
        return {"app": "film-scanner"}

    @app.get("/api/state")
    def state():
        return session.snapshot()

    @app.put("/api/settings")
    def put_settings(changes: dict = Body(...)):
        if "out_dir" in changes:
            changes["out_dir"] = str(folders.to_local_path(str(changes["out_dir"]), wsl))
        port = changes.pop("port", None)
        if changes:
            session.store.update(**changes)
        if port is not None:
            session.set_port(port)
        return session.snapshot()

    @app.post("/api/refresh")
    def refresh():
        session.refresh()
        return session.snapshot()

    @app.post("/api/port")
    def set_port(body: dict = Body(...)):
        session.set_port(str(body.get("port", "")))
        return session.snapshot()

    for route, op in (("calibrate", "calibrate"), ("test-shot", "test_shot"),
                      ("transport-test", "transport_test"), ("scan/start", "scan")):
        def start(op=op):
            session.start(op)
            return session.snapshot()
        app.post(f"/api/{route}", name=op)(start)

    @app.post("/api/scan/stop")
    def stop():
        session.stop()
        return session.snapshot()

    @app.post("/api/scan/shoot")
    def shoot():
        session.shoot()
        return session.snapshot()

    @app.post("/api/move")
    def move(body: dict = Body(...)):
        session.move(body.get("size"), body.get("direction"))
        return session.snapshot()

    @app.get("/api/image.jpg")
    def image():
        jpeg = session.latest_jpeg()
        if jpeg is None:
            return _error(404, "No picture yet")
        return Response(jpeg, media_type="image/jpeg", headers={"Cache-Control": "no-store"})

    @app.get("/api/events/poll")
    def poll(after: int = 0, timeout: float = Query(10.0, ge=0, le=30)):
        return session.events_after(after, timeout)

    @app.get("/api/events")
    def events(after: int = 0):
        def stream():
            last = after
            while True:
                batch = session.events_after(last, 15)
                if not batch:
                    yield ": keep-alive\n\n"
                for e in batch:
                    last = e["id"]
                    yield format_sse(e)
        return StreamingResponse(stream(), media_type="text/event-stream",
                                 headers={"Cache-Control": "no-store"})

    @app.get("/api/folders")
    def list_folders(path: str | None = None):
        p = folders.to_local_path(path, wsl) if path else Path(session.store.load().out_dir)
        while not p.exists() and p != p.parent:     # start from the closest folder that exists
            p = p.parent
        return folders.list_folders(p)

    @app.post("/api/folders")
    def create_folder(body: dict = Body(...)):
        new = folders.create_folder(folders.to_local_path(str(body["path"]), wsl), str(body["name"]))
        return folders.list_folders(new.parent)

    @app.post("/api/open-folder")
    def open_folder():
        out = Path(session.store.load().out_dir).expanduser()
        out.mkdir(parents=True, exist_ok=True)
        folders.open_folder(out, sys.platform, wsl)
        return {"opened": str(out)}

    @app.post("/api/quit")
    def quit_app():
        if not session.quit_allowed():
            return _error(409, "Stop the scan first")
        threading.Timer(0.3, on_quit).start()       # let this response reach the page first
        return {"quitting": True}

    app.mount("/", StaticFiles(directory=STATIC, html=True), name="page")
    return app


# ---------------------------------------------------------------------- running it
def build_config(app: FastAPI, port: int) -> uvicorn.Config:
    # timeout_graceful_shutdown: Quit must not wait for open tabs' live-update connections
    return uvicorn.Config(app, host=HOST, port=port, log_config=None, access_log=False,
                          timeout_graceful_shutdown=2)


def is_running(port: int) -> bool:
    try:
        with urllib.request.urlopen(f"http://{HOST}:{port}/api/ping", timeout=0.5) as r:
            return json.load(r).get("app") == "film-scanner"
    except (OSError, ValueError):
        return False


def default_session() -> Session:
    from film_scanner.arduino import Arduino
    from film_scanner.camera import Gphoto2ShotCamera
    from film_scanner.cli import DEFAULT_CAL
    from film_scanner.settings import SettingsStore
    return Session(SettingsStore(), DEFAULT_CAL, make_camera=Gphoto2ShotCamera,
                   make_arduino=lambda port: Arduino(port))


def _serve(config: uvicorn.Config, on_server: Callable[[uvicorn.Server], None]) -> None:
    server = uvicorn.Server(config)
    on_server(server)
    server.run()


def run(port: int = DEFAULT_PORT, open_browser: bool = True, log_path: Path | None = None,
        is_running_fn: Callable[[int], bool] = is_running,
        open_url: Callable[[str], object] = webbrowser.open,
        serve: Callable | None = None, make_session: Callable[[], Session] = default_session) -> int:
    url = f"http://{HOST}:{port}/"
    if is_running_fn(port):
        # already running (a second double-click): just show it again
        if open_browser:
            open_url(url)
        return 0

    if log_path is not None:
        log_path.parent.mkdir(parents=True, exist_ok=True)
        logging.basicConfig(filename=log_path, level=logging.INFO,
                            format="%(asctime)s %(levelname)s %(name)s: %(message)s")
    session = make_session()
    try:
        session.refresh()
    except Exception as e:            # the page shows what's missing; never fail to start
        log.warning("first device check failed: %s", e)

    holder: dict = {}

    def quit_now():
        session.close()
        if "server" in holder:
            holder["server"].should_exit = True

    config = build_config(create_app(session, on_quit=quit_now), port)
    if open_browser:
        def open_when_up():
            for _ in range(100):
                if is_running_fn(port):
                    open_url(url)
                    return
                time.sleep(0.1)
        threading.Thread(target=open_when_up, daemon=True).start()
    log.info("film-scanner app on %s", url)
    try:
        (serve or (lambda c: _serve(c, lambda s: holder.__setitem__("server", s))))(config)
    finally:
        session.close()
    return 0


def default_log_path() -> Path:
    if sys.platform == "darwin":
        return Path.home() / "Library" / "Logs" / "film-scanner.log"
    return Path.home() / ".local" / "state" / "film-scanner" / "app.log"
