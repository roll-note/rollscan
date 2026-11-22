"use strict";

const FRAMES = {
  "35mm": [["standard", "36 × 24"], ["panoramic", "Panoramic"]],
  "120": [["6x45", "6 × 4.5"], ["6x6", "6 × 6"], ["6x7", "6 × 7"], ["6x9", "6 × 9"]],
};
const FORMAT_NAMES = {
  "35mm": "35mm 36 × 24", pano: "35mm panoramic",
  "6x45": "120, 6 × 4.5", "6x6": "120, 6 × 6", "6x7": "120, 6 × 7", "6x9": "120, 6 × 9",
};
const BUSY = {
  calibrating: "Calibrating…", shooting: "Taking a picture to check the framing…",
  testing: "Testing the motor and servo…", moving: "Moving the film…", scanning: "Scanning…",
};
const IDLE_STATES = ["idle", "error"];

const $ = (id) => document.getElementById(id);
let state = null;
let lastEventId = 0;
let refreshTimer = null;
let events = null;

// ------------------------------------------------------------------ talking to the app
async function api(method, path, body) {
  const res = await fetch(path, {
    method,
    headers: body ? { "Content-Type": "application/json" } : {},
    body: body ? JSON.stringify(body) : undefined,
  });
  let data = null;
  try { data = await res.json(); } catch { /* no body */ }
  if (!res.ok) throw new Error((data && data.error) || `The app answered ${res.status}`);
  return data;
}

async function act(method, path, body) {
  try {
    const snap = await api(method, path, body);
    if (snap && snap.state) render(snap);
    return snap;
  } catch (e) {
    toast(e.message);
    return null;
  }
}

// what the app is doing or what state it is in: kind is info, busy, warn or error
const STATUS_ICONS = { info: "info", busy: "spinner", warn: "warn", error: "alert" };
function showStatus(text, kind = "info") {
  $("status").hidden = !text;
  $("status").dataset.kind = kind;
  $("status-text").textContent = text;
  $("status-icon").setAttribute("href", `#i-${STATUS_ICONS[kind]}`);
}

// what an action answered: shown over the page until dismissed, or for a few seconds
function toast(text, kind = "error") {
  for (const old of $("toasts").children) if (old.dataset.text === text) old.remove();
  const box = document.createElement("div");
  box.className = `toast is-${kind}`;
  box.dataset.text = text;
  box.setAttribute("role", kind === "error" ? "alert" : "status");
  const close = Object.assign(document.createElement("button"), { type: "button", className: "toast-close" });
  close.setAttribute("aria-label", "Dismiss");
  close.append(icon("close"));
  close.addEventListener("click", () => box.remove());
  box.append(icon(kind === "error" ? "alert" : "info"), Object.assign(document.createElement("p"), { textContent: text }), close);
  $("toasts").append(box);
  setTimeout(() => box.remove(), 9000);
}

// a question with two answers, in the app's own dialog: resolves to true on `ok`
function ask({ title, text, ok, danger = false }) {
  const dialog = $("confirm");
  $("confirm-title").textContent = title;
  $("confirm-text").textContent = text;
  $("confirm-ok").textContent = ok;
  $("confirm-ok").className = `btn ${danger ? "btn-danger" : "btn-primary"}`;
  dialog.returnValue = "cancel";
  dialog.showModal();
  return new Promise((done) => {
    dialog.addEventListener("close", () => done(dialog.returnValue === "ok"), { once: true });
  });
}

async function reload() {
  try { render(await api("GET", "/api/state")); }
  catch { showStatus("Lost contact with the app. Is it still running?", "error"); }
}

function scheduleReload() {
  clearTimeout(refreshTimer);
  refreshTimer = setTimeout(reload, 120);
}

function listen() {
  events = new EventSource(`/api/events?after=${lastEventId}`);
  events.onmessage = (msg) => {
    const e = JSON.parse(msg.data);
    lastEventId = e.id;
    if (e.type === "log") addLog(e.text);
    if (e.type === "image") showImage(e.version);
    scheduleReload();
  };
}

// ------------------------------------------------------------------ small builders
function icon(name) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("class", "icon");
  svg.setAttribute("aria-hidden", "true");
  const use = document.createElementNS("http://www.w3.org/2000/svg", "use");
  use.setAttribute("href", `#i-${name}`);
  svg.append(use);
  return svg;
}

// the last two folders are what tells scan folders apart; the full path is in the tooltip
function shortPath(path) {
  const sep = path.includes("\\") ? "\\" : "/";
  const parts = path.split(sep).filter(Boolean);
  return parts.length > 2 ? `…${sep}${parts.slice(-2).join(sep)}` : path;
}

function addLog(text) {
  const li = document.createElement("li");
  li.textContent = text.charAt(0).toUpperCase() + text.slice(1);
  $("log").append(li);
  $("log").scrollTop = $("log").scrollHeight;
}

function showImage(version) {
  if (!version || (state && state.live)) return; // the live view shows more than a still
  const img = $("shot");
  img.src = `/api/image.jpg?v=${version}`;
  img.hidden = false;
  $("empty").hidden = true;
  $("legend").hidden = false;
  $("zoom-tools").hidden = false;
}

// ------------------------------------------------------------------ zooming in the picture
const MAX_ZOOM = 8;
const view = { z: 1, x: 0, y: 0 }; // how much bigger, and how far from the middle, in pixels
let panning = null;
const clamp = (v, min, max) => Math.max(min, Math.min(max, v));
const pictureShown = () => !$("shot").hidden || !$("live").hidden;
// a rectangle is being drawn on the live view: dragging draws, it doesn't move the picture
const drawingMode = () => baseStep === "base" && !!(state && state.live);

function applyZoom() {
  const box = $("canvas").getBoundingClientRect();
  const maxX = box.width * (view.z - 1) / 2;
  const maxY = box.height * (view.z - 1) / 2;
  view.x = clamp(view.x, -maxX, maxX);
  view.y = clamp(view.y, -maxY, maxY);
  $("zoom").style.transform = view.z === 1 ? "" : `translate(${view.x}px, ${view.y}px) scale(${view.z})`;
  $("zoom-level").textContent = `${Math.round(view.z * 100)}%`;
  $("zoom-out").disabled = view.z <= 1;
  $("zoom-in").disabled = view.z >= MAX_ZOOM;
  $("canvas").classList.toggle("is-zoomed", view.z > 1);
}

// zoom to `z`, keeping what is under `at` (pixels from the middle of the viewer) where it is
function zoomTo(z, at = [0, 0]) {
  z = clamp(z, 1, MAX_ZOOM);
  if (Math.abs(z - 1) < 0.02) z = 1;
  const k = z / view.z;
  view.x = at[0] - k * (at[0] - view.x);
  view.y = at[1] - k * (at[1] - view.y);
  view.z = z;
  applyZoom();
}

function fromMiddle(e) {
  const box = $("canvas").getBoundingClientRect();
  return [e.clientX - box.left - box.width / 2, e.clientY - box.top - box.height / 2];
}

$("canvas").addEventListener("wheel", (e) => {
  if (!pictureShown()) return;
  e.preventDefault();
  zoomTo(view.z * Math.exp(-e.deltaY * (e.deltaMode ? 0.05 : 0.0015)), fromMiddle(e));
}, { passive: false });
$("zoom").addEventListener("dblclick", (e) => {
  if (!drawingMode()) zoomTo(view.z > 1 ? 1 : 3, fromMiddle(e));
});
$("zoom").addEventListener("pointerdown", (e) => {
  if (view.z <= 1 || drawingMode() || e.button !== 0) return;
  $("zoom").setPointerCapture(e.pointerId);
  panning = [e.clientX - view.x, e.clientY - view.y];
  $("canvas").classList.add("is-panning");
});
$("zoom").addEventListener("pointermove", (e) => {
  if (!panning) return;
  view.x = e.clientX - panning[0];
  view.y = e.clientY - panning[1];
  applyZoom();
});
for (const end of ["pointerup", "pointercancel"]) {
  $("zoom").addEventListener(end, () => {
    panning = null;
    $("canvas").classList.remove("is-panning");
  });
}
$("zoom-in").addEventListener("click", () => zoomTo(view.z * 1.5));
$("zoom-out").addEventListener("click", () => zoomTo(view.z / 1.5));
$("zoom-reset").addEventListener("click", () => zoomTo(1));
window.addEventListener("resize", applyZoom);

// ------------------------------------------------------------------ the live view
const LIVE = { gap: "#ff3b30", faint: "rgb(150 120 120)", frame: "#30d158", middle: "#fff", picked: "#ffd60a" };
const FOUND = { none: "Frame not found", empty: "No film in view" };
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
let liveSeq = 0;
let liveOn = false;
let liveSize = null; // the size of the picture the frame is looked for in: { w, h }
// The step before a calibration, where the film's base is measured: null (not in it),
// "base" (measure it, or skip) or "frame" (now a frame with a picture, then Calibrate).
let baseStep = null;
let picked = null; // the part of the picture drawn by hand, in the detector's pixels: [x0, x1, y0, y1]
let drawing = null; // while the rectangle is being drawn: where it started

async function decode(blob) {
  if (window.createImageBitmap) return createImageBitmap(blob);
  const img = new Image();
  img.src = URL.createObjectURL(blob);
  try { await img.decode(); } finally { URL.revokeObjectURL(img.src); }
  return img;
}

// the same marks as on a still: the gaps the frame was placed by, the other bright bands,
// the frame's edges and center, and the middle of the picture
function drawLive(picture, found) {
  const canvas = $("live");
  if (canvas.width !== picture.width || canvas.height !== picture.height) {
    canvas.width = picture.width;
    canvas.height = picture.height;
  }
  const ctx = canvas.getContext("2d");
  ctx.drawImage(picture, 0, 0);
  if (!found) return;
  liveSize = { w: found.w, h: found.h };
  const scale = picture.width / found.w;
  const h = picture.height;
  const center = found.w / 2;
  const frame = found.offset_px != null && found.frame_width_px
    ? { center: center + found.offset_px, half: found.frame_width_px / 2 } : null;
  const line = (x, color, width) => {
    ctx.fillStyle = color;
    ctx.fillRect(Math.round(x * scale - width / 2), 0, width, h);
  };
  for (const [x0, x1] of found.gaps) {
    const used = frame && [frame.center - frame.half, frame.center + frame.half]
      .some((x) => x0 - 2 <= x && x <= x1 + 2);
    ctx.strokeStyle = used ? LIVE.gap : LIVE.faint;
    ctx.lineWidth = used ? 3 : 1;
    const inset = ctx.lineWidth / 2;
    ctx.strokeRect(x0 * scale + inset, inset, (x1 - x0) * scale - 2 * inset, h - 2 * inset);
  }
  line(center, LIVE.middle, 1);
  if (frame) {
    line(frame.center - frame.half, LIVE.frame, 1);
    line(frame.center + frame.half, LIVE.frame, 1);
    line(frame.center, LIVE.frame, 3);
  }
  if (baseStep === "base" && picked) {
    const [x0, x1, y0, y1] = picked.map((v) => v * scale);
    ctx.strokeStyle = LIVE.picked;
    ctx.lineWidth = 2;
    ctx.strokeRect(x0, y0, x1 - x0, y1 - y0);
  }
}

// where on the picture the detector looks at (its own pixels) a pointer is. The picture is
// fitted inside its element (object-fit: contain), so it may have bands beside or above it.
function pictureXY(e) {
  const canvas = $("live");
  const box = canvas.getBoundingClientRect();
  const ratio = canvas.width / canvas.height;
  let w = box.width;
  let h = box.height;
  if (w / h > ratio) w = h * ratio; else h = w / ratio;
  const left = box.left + (box.width - w) / 2;
  const top = box.top + (box.height - h) / 2;
  return [
    clamp(Math.round((e.clientX - left) / w * liveSize.w), 0, liveSize.w),
    clamp(Math.round((e.clientY - top) / h * liveSize.h), 0, liveSize.h),
  ];
}

function pickTo(e) {
  const [x, y] = pictureXY(e);
  picked = [Math.min(drawing[0], x), Math.max(drawing[0], x), Math.min(drawing[1], y), Math.max(drawing[1], y)];
}

function liveText(found) {
  if (found.base_out_of_date) {
    return "This film is clearer than the base measured at the calibration: calibrate again for this film";
  }
  if (FOUND[found.status]) return FOUND[found.status];
  const off = Math.round(found.offset_px);
  const where = off === 0 ? "centered" : `${Math.abs(off)} px ${off > 0 ? "right" : "left"} of the center`;
  return `Frame found, ${where}`;
}

function showLiveState(liveState, reason) {
  const held = liveState !== "running";
  $("live").classList.toggle("is-held", held);
  $("live-note").hidden = !held;
  if (liveState === "paused") $("live-note").textContent = "Taking a picture…";
  if (liveState === "down") {
    $("live-note").textContent = `The live view stopped${reason ? ` (${reason})` : ""}. Check the camera, then press Refresh.`;
  }
}

// one loop, for as long as the camera has a live view: ask for the frame after the last
// one shown, draw it, ask again
async function watchLive() {
  if (liveOn) return;
  liveOn = true;
  liveSeq = 0;
  for (const id of ["shot", "empty"]) $(id).hidden = true;
  for (const id of ["live", "live-status", "legend", "zoom-tools"]) $(id).hidden = false;
  while (state && state.live) {
    try {
      const res = await fetch(`/api/live/frame?after=${liveSeq}`);
      if (res.status === 200) {
        liveSeq = Number(res.headers.get("X-Seq"));
        const found = JSON.parse(res.headers.get("X-Overlay") || "null");
        const picture = await decode(await res.blob());
        drawLive(picture, found);
        if (picture.close) picture.close();
        if (found) $("live-status").textContent = liveText(found);
      } else if (res.status !== 204) {
        await sleep(1000); // no live view any more: the state will say so
        continue;
      }
      const liveState = res.headers.get("X-Live-State");
      showLiveState(liveState, res.headers.get("X-Live-Reason"));
      // no frames are coming: don't ask over and over
      if (liveState === "down") await sleep(1000);
      else if (liveState === "paused") await sleep(200);
    } catch { await sleep(1000); }
  }
  liveOn = false;
  for (const id of ["live", "live-note", "live-status", "legend", "zoom-tools"]) $(id).hidden = true;
  $("empty").hidden = false;
  zoomTo(1);
  if (state && state.image_version) showImage(state.image_version);
}

// ------------------------------------------------------------------ rendering
function renderFrames(film, selected, disabled) {
  const group = $("frame-group");
  const current = [...group.querySelectorAll("input")].map((i) => i.value).join();
  const wanted = FRAMES[film].map(([v]) => v).join();
  if (current !== wanted) {
    group.replaceChildren(...FRAMES[film].map(([value, label]) => {
      const l = document.createElement("label");
      const input = Object.assign(document.createElement("input"), { type: "radio", name: "frame", value });
      input.addEventListener("change", () => saveSetting({ frame: value }));
      const span = document.createElement("span");
      span.textContent = label;
      l.append(input, span);
      return l;
    }));
  }
  group.querySelectorAll("input").forEach((i) => { i.checked = i.value === selected; i.disabled = disabled; });
}

function renderSettings(s, locked) {
  const form = $("settings");
  form.querySelectorAll("input[name=film]").forEach((i) => { i.checked = i.value === s.film; i.disabled = locked; });
  form.querySelectorAll("input[name=polarity]").forEach((i) => { i.checked = i.value === s.polarity; i.disabled = locked; });
  renderFrames(s.film, s.frame, locked);
  const typing = form.contains(document.activeElement) && document.activeElement.tagName === "INPUT"
    && document.activeElement.type !== "radio";
  if (!typing) {
    $("name").value = s.name;
    $("file-name").value = s.file_name;
    $("frames").value = s.frames;
    $("start").value = s.start;
  }
  for (const id of ["name", "file-name", "frames", "start", "browse", "open-folder"]) $(id).disabled = locked;
  $("file-name").placeholder = s.name; // left empty, the files are named after the roll
  $("folder-path").textContent = shortPath(s.out_dir);
  $("folder-path").title = s.out_dir;
  $("positives-path").textContent = shortPath(s.out_dir);
  $("positives-path").title = s.out_dir;
  const first = String(s.start).padStart(2, "0");
  const stem = s.file_name.trim() || s.name;
  $("file-example").textContent = `Files: ${stem}_${first}.jpg, ${stem}_${first}.raf…`;
}

function renderDevices(snap) {
  const cam = $("camera-status");
  cam.classList.toggle("is-on", !!snap.camera);
  const untested = snap.camera && !/X-T5/.test(snap.camera) ? " (untested)" : "";
  const setUp = snap.cameras_to_set_up.length > 0;
  cam.querySelector(".device-state").textContent = snap.camera ? `${snap.camera}${untested}` : setUp ? "Needs setting up" : "Not found";
  cam.title = snap.camera ? snap.camera : setUp ? snap.cameras_to_set_up.join(", ") : "Connect the camera in tethered USB mode, then Refresh";

  const scanner = $("scanner-status");
  scanner.classList.toggle("is-on", !!snap.arduino);
  const port = $("port");
  const options = snap.ports.map((p) => new Option(p.device, p.device, false, p.device === snap.arduino));
  if (!snap.ports.length) options.push(new Option("Not found", "", true, true));
  else if (!snap.arduino) options.unshift(new Option("Not connected", "", true, true));
  port.replaceChildren(...options);
  port.disabled = !snap.ports.length || !IDLE_STATES.includes(snap.state);
}

// nothing to show yet: say what would put a picture here
function renderEmpty(snap) {
  const toSetUp = snap.cameras_to_set_up.join(" and ");
  const [title, text] = !snap.camera && toSetUp
    ? ["Set up the camera for Rollscan", `Windows gave the ${toSetUp} its own driver, which Rollscan can't use. `
      + "Setting it up switches it to the WinUSB driver: Windows asks for administrator rights once. "
      + "Afterwards Windows' own apps, like Photos, no longer see this camera."]
    : !snap.camera
      ? ["No camera yet", "Connect it over USB in tethered mode, then press Refresh."]
      : snap.live
        ? ["Waiting for the live view", "What the camera sees will show here."]
        : ["Nothing to look at yet", "Load a strip, then press Check framing to see what the camera sees."];
  $("empty-title").textContent = title;
  $("empty-text").textContent = text;
  $("set-up-camera").hidden = !!snap.camera || !toSetUp;
  $("set-up-camera").disabled = !IDLE_STATES.includes(snap.state);
}

function lastScanText(progress) {
  if (!progress) return "";
  return `Last scan: ${progress.n} of ${progress.of} frame${progress.of === 1 ? "" : "s"} saved.`;
}

function calibrationInfo(snap) {
  const cal = snap.calibration;
  const picked = FORMAT_NAMES[snap.settings.format];
  if (!cal) return { ok: false, text: "Not calibrated yet", short: "Calibrate first" };
  const date = new Date(cal.date).toLocaleDateString(undefined, { day: "numeric", month: "short" });
  const made = FORMAT_NAMES[cal.format] || cal.format;
  if (cal.matches_selection === false) {
    return { ok: false, text: `Calibrated for ${made}: calibrate again for ${picked}`, short: "Calibrate again" };
  }
  if (cal.matches_film === false) {
    return { ok: false, text: "Calibrated for another film: calibrate for this one", short: "Calibrate again" };
  }
  if (cal.matches_camera === false && snap.camera) {
    const how = snap.live ? "with" : "without";
    return { ok: false, text: `Calibrate again: the camera is now used ${how} its live view`, short: "Calibrate again" };
  }
  const base = cal.film_base ? "film base measured" : "film base learned while scanning";
  if (cal.format == null) return { ok: true, text: `Calibrated on ${date}, ${base}`, short: `Calibrated ${date}` };
  return { ok: true, text: `Calibrated for ${made}, ${date}, ${base}`, short: `Calibrated ${date}` };
}

function renderReady(snap, cal) {
  const items = [
    [!!snap.camera, snap.camera ? "Camera connected" : "Connect the camera, then Refresh"],
    [!!snap.arduino, snap.arduino ? "Scanner connected" : "Connect the scanner, then Refresh"],
    [cal.ok, cal.ok ? cal.text : `${cal.text}. Open Setup.`],
  ];
  $("ready").replaceChildren(...items.map(([ok, text]) => {
    const li = document.createElement("li");
    li.className = ok ? "is-ok" : "is-todo";
    li.append(icon(ok ? "check" : "alert"), Object.assign(document.createElement("span"), { textContent: text }));
    return li;
  }));
}

// The step before a calibration. The film's base is measured in a blank frame, or in a gap
// drawn on the live view, or not at all; then a frame with a picture is calibrated on.
function renderBaseStep(snap, busy) {
  $("base-step").hidden = !baseStep;
  $("live").classList.toggle("is-drawable", baseStep === "base" && !!snap.live);
  if (!baseStep) return;
  const measured = snap.measured_base;
  if (baseStep === "base" && measured) baseStep = "frame";
  const asking = baseStep === "base";
  $("base-title").textContent = asking ? "Calibrate: first, this film's base" : "Calibrate: now, a frame";
  $("base-text").textContent = asking
    ? "The scanner finds the gaps between frames by how clear the bare film is, and that changes with every film. "
      + "Put unexposed film in front of the camera and measure it"
      + (snap.live ? ", or draw a rectangle on the picture inside a gap between two frames." : ".")
      + " With neither, skip: the scanner learns it from the frames it finds."
    : "Put a frame with a picture in front of the camera, roughly centered, with the whole height of the window "
      + "in the picture. Then calibrate.";
  $("base-result").hidden = asking;
  $("base-result").textContent = measured
    ? `Film base measured in ${measured.whole_frame ? "a blank frame" : "what you drew"}: `
      + `level ${measured.level.toFixed(3)}, grain ${measured.grain.toFixed(3)}.`
    : "Film base not measured: it will be learned while scanning.";
  $("base-blank").hidden = !asking;
  $("base-picked").hidden = !asking || !snap.live;
  $("base-skip").hidden = !asking;
  $("base-go").hidden = asking;
  $("base-blank").disabled = busy;
  $("base-picked").disabled = busy || !picked;
  $("base-go").disabled = busy;
}

function closeBaseStep() {
  baseStep = null;
  picked = null;
  drawing = null;
  if (state) renderBaseStep(state, false);
}

function render(snap) {
  state = snap;
  lastEventId = Math.max(lastEventId, snap.last_event_id);
  const busy = !IDLE_STATES.includes(snap.state) && snap.state !== "waiting_for_user";
  const scanning = snap.state === "scanning" || snap.state === "waiting_for_user";
  const cal = calibrationInfo(snap);

  renderSettings(snap.settings, scanning);
  renderDevices(snap);
  renderReady(snap, cal);

  const need = (camera) => (!snap.arduino || (camera && !snap.camera) || busy || scanning);
  $("transport-test").disabled = need(false);
  $("test-shot").disabled = need(true);
  $("calibrate").disabled = need(true);
  $("calibrate").textContent = snap.calibration ? "Calibrate again" : "Calibrate";
  $("scan").disabled = need(true) || !snap.calibration;
  $("test-shot").hidden = !!snap.live; // the live view already shows what it would
  document.querySelectorAll("[data-step], [data-frame], #steps input")
    .forEach((b) => { b.disabled = !snap.arduino || busy; });
  renderEmpty(snap);
  $("refresh").disabled = !IDLE_STATES.includes(snap.state);

  $("scan").hidden = scanning;
  $("stop").hidden = !scanning;
  const scanned = snap.scanned_negatives;
  $("to-convert").hidden = scanning || !scanned;
  $("to-convert-text").textContent = `Convert the ${scanned} negative${scanned === 1 ? "" : "s"}`;
  takeScanned();

  $("calibration").textContent = cal.text;
  $("calibration").classList.toggle("is-warn", !cal.ok);
  $("setup-note").textContent = cal.short;
  $("setup-note").classList.toggle("is-warn", !cal.ok);
  if (!cal.ok && !$("setup").dataset.touched) $("setup").open = true;

  if (snap.state === "error") showStatus(snap.message, "error");
  else if (snap.state === "shooting" && snap.live) showStatus("Checking the framing…", "busy");
  else if (BUSY[snap.state]) showStatus(BUSY[snap.state], "busy");
  else if (snap.state === "waiting_for_user") {
    showStatus(snap.waiting && snap.waiting.kind === "film_base"
      ? "Waiting for you: go on with a guess of the film's base, or stop."
      : "Waiting for you to line up the frame.", "warn");
  }
  else if (snap.state === "idle") showStatus(snap.message || lastScanText(snap.progress));

  $("pause").hidden = !snap.waiting;
  if (snap.waiting) {
    const base = snap.waiting.kind === "film_base";
    $("pause-title").textContent = base ? "This film's base looks different" : `Frame ${snap.waiting.n} wasn't found`;
    $("pause-text").textContent = base
      ? "This film is clearer than the base measured at the calibration, so that measure is not this film's. "
        + "Go on with a guess of the base from each picture, or stop and calibrate again for this film."
      : "Line it up with the arrows below, then shoot it.";
    $("shoot").textContent = base ? "Go on with a guess" : "Shoot it";
  }
  renderBaseStep(snap, busy || scanning);

  // before a scan: the plan, which follows the settings. During a scan: its progress.
  // (what the last scan saved is in the status line)
  const frames = snap.settings.frames;
  const p = scanning && snap.progress ? snap.progress : null;
  $("counter-now").textContent = p ? p.n : frames;
  $("counter-of").textContent = p ? `of ${p.of} frame${p.of === 1 ? "" : "s"}`
    : `frame${frames === 1 ? "" : "s"} to scan`;
  $("fill").style.transform = `scaleX(${p && p.of ? p.n / p.of : 0})`;
  document.title = p ? `${p.n} / ${p.of} · Rollscan` : "Rollscan";

  if (snap.live) watchLive();
  else if (snap.image_version && $("shot").hidden) showImage(snap.image_version);
}

// ------------------------------------------------------------------ settings
async function saveSetting(changes) {
  await act("PUT", "/api/settings", changes);
}

document.querySelectorAll("input[name=film]").forEach((r) =>
  r.addEventListener("change", () => saveSetting({ film: r.value })));
document.querySelectorAll("input[name=polarity]").forEach((r) =>
  r.addEventListener("change", () => saveSetting({ polarity: r.value })));
$("name").addEventListener("change", (e) => saveSetting({ name: e.target.value }));
$("file-name").addEventListener("change", (e) => saveSetting({ file_name: e.target.value.trim() }));
for (const id of ["frames", "start"]) {
  $(id).addEventListener("change", (e) => saveSetting({ [id]: Number(e.target.value) }));
}
$("settings").addEventListener("submit", (e) => e.preventDefault());
$("setup").addEventListener("toggle", () => { $("setup").dataset.touched = "1"; });
$("port").addEventListener("change", (e) => { if (e.target.value) act("POST", "/api/port", { port: e.target.value }); });
$("refresh").addEventListener("click", () => act("POST", "/api/refresh"));
$("set-up-camera").addEventListener("click", async () => {
  $("set-up-camera").disabled = true;
  showStatus("Setting up the camera: accept Windows' administrator prompt", "busy");
  await act("POST", "/api/camera/set-up");
  $("set-up-camera").disabled = false;
  if (state) render(state);
});
$("open-folder").addEventListener("click", () => act("POST", "/api/open-folder"));

// ------------------------------------------------------------------ actions
$("transport-test").addEventListener("click", () => act("POST", "/api/transport-test"));
$("test-shot").addEventListener("click", () => act("POST", "/api/test-shot"));
// Calibrate starts with the film's base: what was measured for another film is forgotten
$("calibrate").addEventListener("click", async () => {
  if (!(await act("DELETE", "/api/film-base"))) return;
  baseStep = "base";
  picked = null;
  renderBaseStep(state, false);
  $("base-step").scrollIntoView({ block: "nearest" });
});
$("base-blank").addEventListener("click", () => act("POST", "/api/film-base", { area: null }));
$("base-picked").addEventListener("click", () => picked && act("POST", "/api/film-base", { area: picked }));
$("base-skip").addEventListener("click", () => { baseStep = "frame"; renderBaseStep(state, false); });
$("base-cancel").addEventListener("click", async () => {
  closeBaseStep();
  await act("DELETE", "/api/film-base");
});
$("base-go").addEventListener("click", async () => {
  closeBaseStep();
  await act("POST", "/api/calibrate");
});
// the rectangle is drawn on the live view, and shown with each of its frames
$("live").addEventListener("pointerdown", (e) => {
  if (baseStep !== "base" || !liveSize) return;
  $("live").setPointerCapture(e.pointerId);
  drawing = pictureXY(e);
  pickTo(e);
});
$("live").addEventListener("pointermove", (e) => { if (drawing) pickTo(e); });
$("live").addEventListener("pointerup", (e) => {
  if (!drawing) return;
  pickTo(e);
  drawing = null;
  if (picked[1] - picked[0] < 4 || picked[3] - picked[2] < 16) picked = null; // a click, not a rectangle
  renderBaseStep(state, false);
});
$("scan").addEventListener("click", async () => {
  const cal = state && state.calibration;
  if (cal && cal.matches_selection === false) {
    const ok = await ask({
      title: "Scan with another format's calibration?",
      text: `The scanner is calibrated for ${FORMAT_NAMES[cal.format] || cal.format}, `
        + `but you picked ${FORMAT_NAMES[state.settings.format]}. Frames may not center well.\n\n`
        + "To fix it, cancel, then Calibrate again in Setup.",
      ok: "Scan anyway",
    });
    if (!ok) return;
  }
  const snap = await act("POST", "/api/scan/start");
  if (snap) $("log").replaceChildren();
});
$("stop").addEventListener("click", () => act("POST", "/api/scan/stop"));
$("pause-stop").addEventListener("click", () => act("POST", "/api/scan/stop"));
$("shoot").addEventListener("click", () => act("POST", "/api/scan/shoot"));
$("to-convert").addEventListener("click", () => setMode("convert"));

// ------------------------------------------------------------------ moving the film
// The arrows move the film by a length picked among these, in millimetres; a frame at a
// time has its own buttons.
const STEPS_MM = [0.25, 0.5, 1, 2, 5, 10];
let stepMm = 0.5;
let moving = false; // one move at a time: a key held down doesn't queue them up
try {
  const saved = Number(localStorage.getItem("rollscan.step"));
  if (STEPS_MM.includes(saved)) stepMm = saved;
} catch { /* no storage: the default */ }

function pickStep(mm) {
  stepMm = mm;
  try { localStorage.setItem("rollscan.step", String(mm)); } catch { /* not kept */ }
  $("steps").querySelectorAll("input").forEach((i) => { i.checked = Number(i.value) === mm; });
  for (const b of document.querySelectorAll("[data-step]")) {
    const back = b.dataset.step === "-1";
    b.title = `${back ? "Back" : "Forward"} ${mm} mm (${back ? "←" : "→"})`;
    b.setAttribute("aria-label", `${back ? "Back" : "Forward"} ${mm} millimetres`);
  }
}

$("steps").replaceChildren(...STEPS_MM.map((mm) => {
  const label = document.createElement("label");
  const input = Object.assign(document.createElement("input"), { type: "radio", name: "step", value: mm, disabled: true });
  input.addEventListener("change", () => pickStep(mm));
  const span = document.createElement("span");
  span.textContent = String(mm).replace(/^0\./, ".");
  label.title = `Move ${mm} mm at a time`;
  label.append(input, span);
  return label;
}));
pickStep(stepMm);

async function move(body) {
  if (moving) return;
  moving = true;
  try { await act("POST", "/api/move", body); } finally { moving = false; }
}
document.querySelectorAll("[data-step]").forEach((b) => b.addEventListener("click", () =>
  move({ mm: stepMm, direction: Number(b.dataset.step) })));
document.querySelectorAll("[data-frame]").forEach((b) => b.addEventListener("click", () =>
  move({ size: "frame", direction: Number(b.dataset.frame) })));

// ------------------------------------------------------------------ keyboard shortcuts
// (listed in the Shortcuts dialog: keep the two in step)
document.addEventListener("keydown", (e) => {
  if (e.ctrlKey || e.metaKey || e.altKey) return;
  if (mode !== "scan" && e.key !== "?") return; // nothing moves the film while converting
  if (e.target.closest("input, select, textarea, dialog") || document.querySelector("dialog[open]")) return;
  const press = (button) => {
    if (!button || button.hidden || button.disabled) return;
    e.preventDefault();
    button.click();
  };
  switch (e.key) {
    case "ArrowLeft":
    case "ArrowRight": {
      const dir = e.key === "ArrowRight" ? "1" : "-1";
      press(document.querySelector(e.shiftKey ? `[data-frame="${dir}"]` : `[data-step="${dir}"]`));
      break;
    }
    case "ArrowUp":
    case "ArrowDown": {
      const next = STEPS_MM[STEPS_MM.indexOf(stepMm) + (e.key === "ArrowUp" ? 1 : -1)];
      e.preventDefault();
      if (next) pickStep(next);
      break;
    }
    case "+": case "=": press($("zoom-tools").hidden ? null : $("zoom-in")); break;
    case "-": press($("zoom-tools").hidden ? null : $("zoom-out")); break;
    case "0": press($("zoom-tools").hidden ? null : $("zoom-reset")); break;
    case "s": case "S": press($("scan")); break;
    case "Escape": press($("stop")); break;
    case "Enter":
      // on a button, Enter presses that button
      if (!e.target.closest("button, summary, a") && !$("pause").hidden) press($("shoot"));
      break;
    case "f": case "F": press($("test-shot")); break;
    case "r": case "R": press($("refresh")); break;
    case "?": e.preventDefault(); $("shortcuts").showModal(); break;
    default:
  }
});
$("show-shortcuts").addEventListener("click", () => $("shortcuts").showModal());

$("quit").addEventListener("click", async () => {
  const sure = await ask({
    title: "Quit Rollscan?",
    text: "This releases the camera and the scanner.",
    ok: "Quit",
    danger: true,
  });
  if (!sure) return;
  const res = await act("POST", "/api/quit");
  if (res) {
    if (events) events.close();       // lets the app shut down right away
    $("stopped").hidden = false;
  }
});

// a newer version is out: said in the bar, and its download page opened in the browser
api("GET", "/api/new-version").then((newer) => {
  if (!newer) return;
  $("new-version-text").textContent = `Version ${newer.version} is out`;
  $("new-version").hidden = false;
}).catch(() => { /* can't tell: nothing to say */ });
$("new-version").addEventListener("click", () => act("POST", "/api/new-version/open"));

// ------------------------------------------------------------------ folder browser
let browsing = null;

function folderError(text) {
  $("folders-error").textContent = text;
  $("folders-error").hidden = !text;
}

async function browse(path) {
  try {
    browsing = await api("GET", `/api/folders${path ? `?path=${encodeURIComponent(path)}` : ""}`);
  } catch (e) {
    if ($("folders").open) folderError(e.message); else toast(e.message);
    return;
  }
  folderError("");
  $("dialog-path").textContent = browsing.path;
  const items = [];
  if (browsing.parent) items.push(["up", "Up one level", browsing.parent]);
  for (const root of browsing.roots) items.push(["folder", root, root]); // other drives, on Windows
  for (const name of browsing.folders) items.push(["folder", name, `${browsing.path}/${name}`]);
  $("folder-list").replaceChildren(...items.map(([kind, label, target]) => {
    const li = document.createElement("li");
    const b = document.createElement("button");
    b.type = "button";
    b.append(icon(kind), Object.assign(document.createElement("span"), { textContent: label }));
    b.addEventListener("click", () => browse(target));
    li.append(b);
    return li;
  }));
}

for (const id of ["browse", "positives-browse"]) {
  $(id).addEventListener("click", async () => {
    await browse(state ? state.settings.out_dir : "");
    $("folders").showModal();
  });
}
$("create-folder").addEventListener("click", async () => {
  const name = $("new-folder").value.trim();
  if (!name || !browsing) return;
  try {
    await api("POST", "/api/folders", { path: browsing.path, name });
    $("new-folder").value = "";
    await browse(`${browsing.path}/${name}`);
  } catch (e) { folderError(e.message); }
});
$("use-folder").addEventListener("click", async () => {
  if (browsing) await saveSetting({ out_dir: browsing.path });
  $("folders").close();
});

// ------------------------------------------------------------------ converting negatives
// The other half of the app: RAW files of colour negatives come in, each is shown as a
// positive, and what is drawn on one (the film's base, the frame) serves for all of them.
let mode = "scan";
const DRAWN = { base: "#ffd60a", frame: "#30d158", greys: "#64d2ff" };
const room = {
  negatives: [],   // what the app holds: { id, name, w, h }
  loading: [],     // names of the files being read
  current: null,   // the id of the negative shown
  base: null,      // { area, from, rgb }: drawn on the negative `from`, measured as `rgb`
  frame: null,     // [x0, x1, y0, y1] in the RAW file's pixels: the first frame drawn, for every negative without one of its own
  frames: new Map(), // the negatives' own frames, drawn or moved on them: id -> [x0, x1, y0, y1]
  layers: null,    // { rgb, how, from }: the layers' contrasts set for every negative, or null to measure them on each
  greys: null,     // { from, areas }: what was grey in the scene, picked on the negative `from`
  picking: false,  // the next click on the picture picks a grey for the mid-tones
  converted: new Set(), // the ids of the negatives shown as positives: the others as shot
  selected: new Set(), // the ids ticked in the list: Convert and Save act on all of them
  cropView: false, // show only the frame, when there is one
  turns: new Map(), // quarter turns clockwise each negative is shown and saved with: id -> 1..3
  adjust: new Map(), // what is changed on each negative's positive: id -> { black, white, ..., black_and_white, curves }
  picture: null,   // what is shown of the current negative
  report: null,    // what its conversion found, when it is shown converted
  seq: 0,          // only the last conversion asked for is shown
  busy: false,     // saving
};
const MOVING = "Drag inside it to move it, its edges or corners to resize it; start outside it to draw another.";
let roomDrawing = null; // while a rectangle is being drawn: { kind, from: [x, y], area }
let developing = null; // the positive being made while a slider moves, until it is shown
let developAgain = false; // a value changed while it was being made

const ADJUSTS = [...document.querySelectorAll("input[data-adjust]")];
const currentNegative = () => room.negatives.find((n) => n.id === room.current) || null;
// the frame of a negative: its own, or the one shared by every negative
const frameOf = (id) => room.frames.get(id) || room.frame;
const showsCrop = () => room.cropView && !!frameOf(room.current);
const drawKind = () => document.querySelector("input[name=draw]:checked").value;

function setMode(next) {
  mode = next;
  $("scan-view").hidden = mode !== "scan";
  $("convert-view").hidden = mode !== "convert";
  document.querySelectorAll("input[name=mode]").forEach((i) => { i.checked = i.value === mode; });
  try { localStorage.setItem("rollscan.mode", mode); } catch { /* not kept */ }
  if (mode === "scan") applyZoom(); else drawPositive();
  takeScanned();
}

function convertStatus(text, kind = "info") {
  $("convert-status").hidden = !text;
  $("convert-status").dataset.kind = kind;
  $("convert-status-text").textContent = text;
  $("convert-status-icon").setAttribute("href", `#i-${STATUS_ICONS[kind]}`);
}

function convertLog(text) {
  const li = document.createElement("li");
  li.textContent = text;
  $("convert-log").append(li);
  $("convert-log").scrollTop = $("convert-log").scrollHeight;
}

// how a negative is to be converted: the base is measured where it was drawn, and given
// as numbers to the other negatives
function recipeFor(id) {
  const recipe = {
    clip_shadows: clamp(Number($("clip-shadows").value) || 0, 0, 10),
    clip_highlights: clamp(Number($("clip-highlights").value) || 0, 0, 1),
    crop: $("crop").checked,
    frame: frameOf(id),
  };
  if (room.base && room.base.from === id) recipe.base_area = room.base.area;
  else if (room.base && room.base.rgb) recipe.base = room.base.rgb;
  if (room.layers) recipe.layers = room.layers.rgb;
  if (turnsOf(id)) recipe.rotate = turnsOf(id);
  // the sliders run from -100 to 100, the conversion counts from -1 to 1; the curves and
  // black and white go as they are
  if (room.adjust.has(id)) {
    recipe.adjust = Object.fromEntries(Object.entries(room.adjust.get(id))
      .map(([k, v]) => [k, typeof v === "number" ? v / 100 : v]));
  }
  return recipe;
}

// quarter turns clockwise the negative is shown and saved with
const turnsOf = (id) => room.turns.get(id) || 0;
// the negatives ticked in the list, in its order
const pickedIds = () => room.negatives.filter((n) => room.selected.has(n.id)).map((n) => n.id);

function drawPositive() {
  const canvas = $("positive");
  const negative = currentNegative();
  const picture = room.picture;
  canvas.hidden = !picture || !negative;
  $("positive-empty").hidden = !canvas.hidden || room.current != null;
  if (canvas.hidden) return;
  const scale = picture.width / negative.w;
  // only the frame, when that is asked for and there is one: nothing is drawn on it then
  const cropped = showsCrop();
  canvas.classList.toggle("is-drawable", !cropped);
  if (cropped) canvas.style.cursor = "";
  const frame = frameOf(negative.id);
  const [sx, sy, sw, sh] = cropped
    ? [Math.floor(frame[0] * scale), Math.floor(frame[2] * scale),
      Math.max(1, Math.round((frame[1] - frame[0]) * scale)), Math.max(1, Math.round((frame[3] - frame[2]) * scale))]
    : [0, 0, picture.width, picture.height];
  // turned, the canvas is as wide as the picture is high
  const turns = turnsOf(negative.id);
  const [cw, ch] = turns % 2 ? [sh, sw] : [sw, sh];
  if (canvas.width !== cw || canvas.height !== ch) {
    canvas.width = cw;
    canvas.height = ch;
  }
  const ctx = canvas.getContext("2d");
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  if (turns === 1) ctx.translate(cw, 0);
  else if (turns === 2) ctx.translate(cw, ch);
  else if (turns === 3) ctx.translate(0, ch);
  ctx.rotate(turns * Math.PI / 2);
  ctx.drawImage(picture, sx, sy, sw, sh, 0, 0, sw, sh);
  if (cropped) return;
  const outline = (area, color, dashed) => {
    const [x0, x1, y0, y1] = area.map((v) => v * scale);
    ctx.lineWidth = Math.max(2, picture.width / 600);
    ctx.setLineDash(dashed ? [ctx.lineWidth * 4, ctx.lineWidth * 3] : []);
    ctx.strokeStyle = color;
    ctx.strokeRect(x0, y0, x1 - x0, y1 - y0);
  };
  const drawn = roomDrawing && roomDrawing.area ? roomDrawing.kind : null;
  if (frame && drawn !== "frame") outline(frame, DRAWN.frame, false);
  if (room.base && room.base.from === negative.id && drawn !== "base") outline(room.base.area, DRAWN.base, false);
  if (room.greys && room.greys.from === negative.id) for (const area of room.greys.areas) outline(area, DRAWN.greys, false);
  if (drawn) outline(roomDrawing.area, DRAWN[drawn] || DRAWN.greys, true);
}

function renderRoom() {
  const negative = currentNegative();
  const items = room.negatives.map((n) => {
    const li = document.createElement("li");
    li.classList.toggle("is-current", n.id === room.current);
    const pick = Object.assign(document.createElement("input"), { type: "checkbox", className: "negative-pick" });
    pick.checked = room.selected.has(n.id);
    pick.disabled = room.busy;
    pick.setAttribute("aria-label", `Select ${n.name}`);
    pick.title = "Select it: Convert and Save then act on every negative selected";
    pick.addEventListener("change", () => {
      if (pick.checked) room.selected.add(n.id); else room.selected.delete(n.id);
      renderRoom();
    });
    const name = Object.assign(document.createElement("button"), { type: "button", className: "negative-name", textContent: n.name });
    name.title = `${n.name}, ${n.w} × ${n.h}`;
    if (n.id === room.current) name.setAttribute("aria-current", "true");
    name.addEventListener("click", () => selectNegative(n.id));
    const remove = Object.assign(document.createElement("button"), { type: "button", className: "negative-remove" });
    remove.setAttribute("aria-label", `Remove ${n.name}`);
    remove.title = "Remove from the list (the file itself is not touched)";
    remove.disabled = room.busy;
    remove.append(icon("close"));
    remove.addEventListener("click", () => removeNegative(n.id));
    li.append(pick, name, remove);
    return li;
  });
  const picked = pickedIds();
  $("pick-all-row").hidden = room.negatives.length < 2;
  $("pick-all").checked = picked.length > 0 && picked.length === room.negatives.length;
  $("pick-all").indeterminate = picked.length > 0 && picked.length < room.negatives.length;
  $("pick-all").disabled = room.busy;
  for (const name of room.loading) {
    const li = document.createElement("li");
    li.className = "is-loading";
    li.append(Object.assign(document.createElement("span"), { className: "negative-name", textContent: `${name}: reading…` }));
    li.firstChild.style.display = "flex";
    li.firstChild.style.alignItems = "center";
    items.push(li);
  }
  $("negatives").replaceChildren(...items);

  $("draw-step").hidden = !negative;
  const from = room.base && room.negatives.find((n) => n.id === room.base.from);
  $("crop-view").disabled = !frameOf(room.current);
  $("crop-view").checked = showsCrop();
  const greysOn = room.greys && room.negatives.find((n) => n.id === room.greys.from);
  $("draw-text").textContent = room.picking
    ? "Click on something that was grey in the scene, or drag a rectangle over it: its warmth and tint are set to make it grey. Escape to stop."
    : showsCrop()
    ? "Only the frame is shown. Untick Crop to the frame, On the screen, to draw on the picture or to move what is drawn."
    : drawKind() === "base"
    ? "Click on bare film, in a gap between two frames or on the rebate, or drag a rectangle there: bare film and nothing else. "
      + "It is measured once and serves for every negative here, so they must be of the same film. "
      + (room.base
        ? (room.base.rgb ? `Measured${from ? ` in ${from.name}` : ""}. ` : "Measuring… ") + (drawnArea("base") ? MOVING : "")
        : "Not drawn yet: the clearest film in each picture is taken for it.")
    : drawKind() === "greys"
    ? "Click on things that were grey in the scene (a grey card, a white wall, a cloud, asphalt), or drag a rectangle over one. "
      + "The colour layers' contrasts are solved from them and serve for every negative here. One grey is enough, the film's base "
      + "being another; more, from dark to light, give a surer result. "
      + (room.greys
        ? `${room.greys.areas.length} picked${greysOn ? ` on ${greysOn.name}` : ""}.`
        : "None picked yet.")
    : "Drag a rectangle just inside the frame, leaving out the rebate, the gaps and the film holder. "
      + "The black and white points are measured there. "
      + (room.frames.has(room.current)
        ? `This negative has a frame of its own. ${MOVING}`
        : room.frame
        ? `This is the frame of every negative without one of its own: moving it, or drawing another, gives this one its own. ${MOVING}`
        : "Not drawn yet: the first one drawn serves every negative, and until then the middle of each picture is used.");
  $("clear-base").disabled = !room.base;
  $("clear-frame").disabled = !frameOf(room.current);
  $("share-frame").disabled = !room.frames.has(room.current);
  $("clear-greys").disabled = !room.greys;

  const report = room.report;
  $("measured").hidden = !report;
  const numbers = (values, digits) => values.map((v) => v.toFixed(digits)).join("  ");
  if (report) {
    $("m-base").textContent = numbers(report.base, 3);
    $("m-wb").textContent = numbers(report.wb, 2);
    $("m-black").textContent = numbers(report.black, 2);
    $("m-white").textContent = numbers(report.white, 2);
    $("m-layers").textContent = numbers(report.layers, 2) + (report.layers_measured ? "" : "  set");
  }
  const warnings = report ? report.warnings : [];
  const checks = warnings.map((text) => [false, text]);
  if (report && !warnings.length) checks.push([true, "Nothing to check in this conversion"]);
  $("warnings").replaceChildren(...checks.map(([ok, text]) => {
    const li = document.createElement("li");
    li.className = ok ? "is-ok" : "is-todo";
    li.append(icon(ok ? "check" : "alert"), Object.assign(document.createElement("span"), { textContent: text }));
    return li;
  }));

  // the layers: set for every negative, or measured on each and shown as such
  const measuredLayers = report && report.layers_measured ? report.layers : null;
  for (const [id, c] of [["layer-red", 0], ["layer-blue", 2]]) {
    if (document.activeElement !== $(id)) $(id).value = room.layers ? room.layers.rgb[c].toFixed(2) : "";
    $(id).placeholder = measuredLayers ? measuredLayers[c].toFixed(2) : "measured";
    $(id).disabled = room.busy;
  }
  const keptFrom = room.layers && room.layers.from ? ` on ${room.layers.from}` : "";
  $("layers-text").textContent = !room.layers
    ? `Measured on each negative${measuredLayers ? ", as shown greyed for this one" : ""}.`
    : room.layers.how === "hand" ? "Set by hand, for every negative."
    : room.layers.how === "kept" ? `Measured${keptFrom}, kept for every negative.`
    : `Solved from greys picked${keptFrom}, for every negative.`;
  $("layers-keep").disabled = room.busy || !!room.layers || !measuredLayers;
  $("layers-auto").disabled = room.busy || !room.layers;

  // what the adjustments and Save this positive act on is still the negative shown
  const converted = !!negative && room.converted.has(negative.id);
  // with negatives selected, Convert turns them all into positives, or all back
  const allPicked = picked.length > 0 && picked.every((id) => room.converted.has(id));
  const back = picked.length ? allPicked : converted;
  const many = picked.length ? ` ${picked.length} selected` : "";
  $("convert-one").disabled = (!negative && !picked.length) || room.busy;
  $("convert-one").className = back ? "btn btn-block" : "btn btn-primary btn-big";
  $("convert-one").replaceChildren(...(back
    ? [document.createTextNode(picked.length > 1 ? `Show the${many} as negatives again`
      : picked.length ? "Show the one selected as a negative again" : "Show the negative again")]
    : [icon("play"), Object.assign(document.createElement("span"), { textContent: `Convert${many}` })]));
  // the adjustments are the shown negative's own, and move nothing until it is converted
  const adjusted = (negative && room.adjust.get(negative.id)) || {};
  const locked = !converted || room.busy;
  const grey = !!adjusted.black_and_white;
  $("adj-bw").checked = grey;
  $("adj-bw").disabled = locked;
  for (const slider of ADJUSTS) {
    const key = slider.dataset.adjust;
    const value = adjusted[key] || 0;
    const typed = document.querySelector(`[data-adjust-value="${key}"]`);
    // in black and white there is no colour left for saturation to change
    const off = locked || (grey && key === "saturation");
    slider.value = value;
    slider.disabled = off;
    // what is being typed is left alone: "-" or an empty field on the way to a number
    if (document.activeElement !== typed) typed.value = value;
    typed.disabled = off;
    document.querySelector(`[data-adjust-reset="${key}"]`).disabled = off || !value;
  }
  $("adj-reset").disabled = locked || !Object.values(adjusted).some((v) => v);
  if (locked) room.picking = false;
  $("pick-grey").disabled = locked;
  $("pick-grey").setAttribute("aria-pressed", String(room.picking));
  document.querySelectorAll("[data-contrast]").forEach((b) => { b.disabled = locked; });
  // in black and white, only the curve of all three channels is left
  if (grey && curveChannel() !== "master") document.querySelector("input[name=curve-channel][value=master]").checked = true;
  document.querySelectorAll("input[name=curve-channel]").forEach((r) => {
    r.disabled = locked || (grey && r.value !== "master");
  });
  $("curve").classList.toggle("is-locked", locked);
  $("curve-reset").disabled = locked || !(adjusted.curves && adjusted.curves[curveChannel()]);
  drawCurve(adjusted.curves || {});
  $("save-one").classList.toggle("btn-primary", converted);
  $("save-one").disabled = !negative || room.busy;
  $("save-all").disabled = (!picked.length && room.negatives.length < 2) || room.busy;
  $("save-all").textContent = picked.length ? `Save${many}`
    : room.negatives.length > 1 ? `Save all ${room.negatives.length}` : "Save all";
  $("add-negatives").disabled = room.busy;
  for (const id of ["turn-left", "turn-right"]) $(id).disabled = !negative || room.busy;
  drawPositive();
}

// the small positive of a negative with what is set now, and what the conversion found
async function previewOf(id) {
  const res = await fetch(`/api/negatives/${id}/preview`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(recipeFor(id)),
  });
  if (!res.ok) {
    const data = await res.json().catch(() => null);
    throw new Error((data && data.error) || `The app answered ${res.status}`);
  }
  return { report: JSON.parse(res.headers.get("X-Report") || "null"), blob: await res.blob() };
}

// The base drawn on a negative still shown as shot: measured now, without converting what
// is shown, so that it serves for the other negatives.
async function measureBase(id) {
  try {
    const { report } = await previewOf(id);
    if (report && room.base && room.base.from === id) room.base.rgb = report.base;
  } catch (e) {
    toast(e.message);
  }
  renderRoom();
}

// shows the current negative again: as shot, or converted with what is set now once
// Convert was pressed for it
async function develop() {
  const id = room.current;
  if (id == null) return;
  const seq = ++room.seq;
  const converted = room.converted.has(id);
  convertStatus(converted ? "Converting…" : "", "busy");
  try {
    let report = null;
    let blob;
    if (converted) ({ report, blob } = await previewOf(id));
    else {
      const res = await fetch(`/api/negatives/${id}/negative.jpg`);
      if (!res.ok) {
        const data = await res.json().catch(() => null);
        throw new Error((data && data.error) || `The app answered ${res.status}`);
      }
      blob = await res.blob();
    }
    const picture = await decode(blob);
    if (seq !== room.seq) {
      if (picture.close) picture.close();
      return;
    }
    if (room.picture && room.picture.close) room.picture.close();
    room.picture = picture;
    room.report = report;
    if (report && room.base && room.base.from === id) room.base.rgb = report.base;
    convertStatus("");
  } catch (e) {
    if (seq !== room.seq) return;
    convertStatus(e.message, "error");
  }
  renderRoom();
}

// While a slider moves, the positive follows it: made again as soon as the last one is
// shown, with the values set by then. One at a time, so the app never falls behind.
function developSoon() {
  if (developing) {
    developAgain = true;
    return;
  }
  developing = develop().finally(() => {
    developing = null;
    if (developAgain) {
      developAgain = false;
      developSoon();
    }
  });
}

function selectNegative(id) {
  if (room.current !== id) {
    if (room.picture && room.picture.close) room.picture.close();
    room.picture = null;
    room.report = null;
  }
  room.current = id;
  renderRoom();
  if (id == null) convertStatus(""); else develop();
}

// Files picked or dropped in a browser come with their content; files dropped on the
// app's window come as the place they are in (a string), and the app reads them there.
let adding = Promise.resolve(); // one file at a time, in the order they came
function addNegatives(files) {
  for (const file of files) {
    const name = typeof file === "string" ? file.split(/[\\/]/).pop() : file.name;
    room.loading.push(name);
    adding = adding.then(async () => {
      try {
        const res = typeof file === "string"
          ? await fetch("/api/negatives/path", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ path: file }),
          })
          : await fetch(`/api/negatives?name=${encodeURIComponent(name)}`, {
            method: "POST",
            headers: { "Content-Type": "application/octet-stream" },
            body: file,
          });
        const data = await res.json().catch(() => null);
        if (!res.ok) throw new Error((data && data.error) || `The app answered ${res.status}`);
        room.negatives.push(data);
        if (room.current == null) selectNegative(data.id);
      } catch (e) {
        toast(e.message.includes(name) ? e.message : `${name}: ${e.message}`);
      }
      room.loading.splice(room.loading.indexOf(name), 1);
      renderRoom();
    });
  }
  renderRoom();
}

// The RAW files the latest scan of negatives saved come in by themselves while Convert is
// shown, during the scan as after it. The app hands each over once: one removed stays out.
let takingScanned = false;
async function takeScanned() {
  if (mode !== "convert" || takingScanned || !(state && state.scanned_negatives)) return;
  takingScanned = true;
  try {
    addNegatives(await api("POST", "/api/negatives/scanned"));
    scheduleReload(); // the scan's view no longer offers them
  } catch (e) {
    toast(e.message);
  }
  takingScanned = false;
}

// what the app's window calls: files are over it, or were dropped on it
window.rollscanDragging = (over) => { $("drop-here").hidden = !over || room.busy; };
window.rollscanDropped = (paths) => {
  $("drop-here").hidden = true;
  if (room.busy) return;
  if (mode !== "convert") setMode("convert"); // dropping files says what they are for
  addNegatives(paths);
};

async function removeNegative(id) {
  try {
    room.negatives = await api("DELETE", `/api/negatives/${id}`);
  } catch (e) {
    toast(e.message);
    return;
  }
  // what was measured on it still holds for the others
  if (room.base && room.base.from === id) room.base = room.base.rgb ? { ...room.base, from: null } : null;
  room.converted.delete(id);
  room.selected.delete(id);
  room.adjust.delete(id);
  room.turns.delete(id);
  room.frames.delete(id);
  if (room.current === id) selectNegative(room.negatives.length ? room.negatives[0].id : null);
  else renderRoom();
}

async function saveNegatives(ids) {
  room.busy = true;
  renderRoom();
  let failed = 0;
  for (const [i, id] of ids.entries()) {
    const negative = room.negatives.find((n) => n.id === id);
    if (!negative) continue;
    convertStatus(ids.length > 1 ? `Saving ${negative.name} (${i + 1} of ${ids.length})…` : `Saving ${negative.name}…`, "busy");
    try {
      const done = await api("POST", `/api/negatives/${id}/save`, recipeFor(id));
      const name = done.saved.split(/[\\/]/).pop();
      const told = done.report.warnings.length;
      convertLog(`${name}, ${done.w} × ${done.h}${told ? ` (${told} thing${told === 1 ? "" : "s"} to check)` : ""}`);
    } catch (e) {
      failed += 1;
      convertLog(`${negative.name} was not saved: ${e.message}`);
    }
  }
  room.busy = false;
  const saved = ids.length - failed;
  const where = state ? shortPath(state.settings.out_dir) : "the scans' folder";
  if (failed) convertStatus(`${failed} of ${ids.length} not saved: see below.`, "error");
  else convertStatus(`${saved} positive${saved === 1 ? "" : "s"} saved in ${where}.`);
  renderRoom();
}

// where the picture is on the screen: it is fitted inside its element
function pictureBox() {
  const canvas = $("positive");
  const box = canvas.getBoundingClientRect();
  const ratio = canvas.width / canvas.height;
  let w = box.width;
  let h = box.height;
  if (w / h > ratio) w = h * ratio; else h = w / ratio;
  return { left: box.left + (box.width - w) / 2, top: box.top + (box.height - h) / 2, w, h };
}

// where in the RAW file's pixels a pointer is: on the whole picture, or on the frame alone
// when only the frame is shown, the turn the picture is shown with undone
function negativeXY(e) {
  const negative = currentNegative();
  const { left, top, w, h } = pictureBox();
  const [x0, x1, y0, y1] = showsCrop() ? frameOf(negative.id) : [0, negative.w, 0, negative.h];
  const u = (e.clientX - left) / w;
  const v = (e.clientY - top) / h;
  const [fx, fy] = [[u, v], [v, 1 - u], [1 - u, 1 - v], [1 - v, u]][turnsOf(negative.id)];
  return [
    clamp(Math.round(x0 + fx * (x1 - x0)), x0, x1),
    clamp(Math.round(y0 + fy * (y1 - y0)), y0, y1),
  ];
}

// the rectangle of the kind being drawn, when it shows on this negative and can be moved
function drawnArea(kind) {
  const negative = currentNegative();
  if (!negative || kind === "greys" || kind === "neutral") return null;
  if (kind === "frame") return frameOf(negative.id);
  return room.base && room.base.from === negative.id ? room.base.area : null;
}

// What a pointer would take hold of: nothing (a new rectangle is drawn from there), the
// inside of the rectangle (it is moved), or its edges and corners (it is resized). The
// edges are caught within a few pixels of the screen; a rectangle too small to tell its
// edges from its inside is only moved.
function gripAt(e) {
  const kind = drawKind();
  const area = drawnArea(kind);
  if (!area) return null;
  const negative = currentNegative();
  const [x, y] = negativeXY(e);
  // a few pixels of the screen, in the RAW file's: turned, its width is shown upright
  const box = pictureBox();
  const near = 8 * negative.w / (turnsOf(negative.id) % 2 ? box.h : box.w);
  const [x0, x1, y0, y1] = area;
  if (x < x0 - near || x > x1 + near || y < y0 - near || y > y1 + near) return null;
  const small = x1 - x0 < 4 * near || y1 - y0 < 4 * near;
  const edges = small ? [false, false, false, false]
    : [Math.abs(x - x0) <= near, Math.abs(x - x1) <= near, Math.abs(y - y0) <= near, Math.abs(y - y1) <= near];
  if (small && (x < x0 || x > x1 || y < y0 || y > y1)) return null;
  return { kind, area, edges, move: !edges.some(Boolean) };
}

function gripCursor(grip) {
  if (!grip) return "crosshair";
  if (grip.move) return "move";
  const [l, r, t, b] = grip.edges;
  // on a picture shown a quarter turned, the picture's sides are the screen's ends
  const turned = turnsOf(room.current) % 2 === 1;
  if ((l && t) || (r && b)) return turned ? "nesw-resize" : "nwse-resize";
  if ((r && t) || (l && b)) return turned ? "nwse-resize" : "nesw-resize";
  return (l || r) !== turned ? "ew-resize" : "ns-resize";
}

function drawTo(e) {
  const negative = currentNegative();
  const [x, y] = negativeXY(e);
  const [fx, fy] = roomDrawing.from;
  const grip = roomDrawing.grip;
  if (!grip) {
    roomDrawing.area = [Math.min(fx, x), Math.max(fx, x), Math.min(fy, y), Math.max(fy, y)];
  } else if (grip.move) {
    // the whole rectangle follows the pointer, and stays in the picture
    const [x0, x1, y0, y1] = grip.area;
    const dx = clamp(x - fx, -x0, negative.w - x1);
    const dy = clamp(y - fy, -y0, negative.h - y1);
    roomDrawing.area = [x0 + dx, x1 + dx, y0 + dy, y1 + dy];
  } else {
    // the edges held follow the pointer; the others stay, and are never crossed
    const least = Math.round(Math.max(negative.w, negative.h) / 100);
    let [x0, x1, y0, y1] = grip.area;
    const [l, r, t, b] = grip.edges;
    if (l) x0 = clamp(x0 + x - fx, 0, x1 - least);
    if (r) x1 = clamp(x1 + x - fx, x0 + least, negative.w);
    if (t) y0 = clamp(y0 + y - fy, 0, y1 - least);
    if (b) y1 = clamp(y1 + y - fy, y0 + least, negative.h);
    roomDrawing.area = [x0, x1, y0, y1];
  }
  drawPositive();
}

$("positive").addEventListener("pointerdown", (e) => {
  if (!currentNegative() || room.busy || e.button !== 0 || (showsCrop() && !room.picking)) return;
  $("positive").setPointerCapture(e.pointerId);
  const kind = room.picking ? "neutral" : drawKind();
  roomDrawing = { kind, from: negativeXY(e), area: null, grip: room.picking ? null : gripAt(e) };
});
$("positive").addEventListener("pointermove", (e) => {
  if (roomDrawing) drawTo(e);
  else if (currentNegative()) {
    $("positive").style.cursor = room.picking ? "crosshair" : room.busy || showsCrop() ? "" : gripCursor(gripAt(e));
  }
});
$("positive").addEventListener("pointerup", (e) => {
  if (!roomDrawing) return;
  drawTo(e);
  const { kind, area, grip } = roomDrawing;
  roomDrawing = null;
  const negative = currentNegative();
  // a click, not a rectangle: less than a hundredth of the picture across
  const least = Math.max(negative.w, negative.h) / 100;
  let picked = area;
  if (grip) {
    // taken hold of and let go where it was: nothing changes
    if (area.every((v, i) => v === grip.area[i])) {
      drawPositive();
      return;
    }
  } else if (area[1] - area[0] < least || area[3] - area[2] < least) {
    if (kind === "frame") {
      drawPositive();
      return;
    }
    // for the base and the greys, a click is enough: a small square around it, a few
    // thousand pixels whose median no grain, dust or single pixel moves
    const side = Math.round(least);
    const x0 = clamp(Math.round((area[0] + area[1]) / 2 - side / 2), 0, negative.w - side);
    const y0 = clamp(Math.round((area[2] + area[3]) / 2 - side / 2), 0, negative.h - side);
    picked = [x0, x0 + side, y0, y0 + side];
  }
  if (kind === "neutral") {
    pickNeutral(negative.id, picked);
    return;
  }
  if (kind === "greys") {
    const before = room.greys && room.greys.from === negative.id ? room.greys.areas : [];
    room.greys = { from: negative.id, areas: [...before, picked] };
    renderRoom();
    solveLayers(negative.id);
    return;
  }
  if (kind === "base") room.base = { area: picked, from: negative.id, rgb: null };
  // the first frame serves every negative; any drawn or moved after that, this one alone
  else if (!room.frame) room.frame = picked;
  else room.frames.set(negative.id, picked);
  renderRoom();
  if (room.converted.has(negative.id)) develop();
  else if (kind === "base") measureBase(negative.id);
});
$("positive").addEventListener("pointercancel", () => { roomDrawing = null; drawPositive(); });

document.querySelectorAll("input[name=mode]").forEach((r) =>
  r.addEventListener("change", () => setMode(r.value)));
document.querySelectorAll("input[name=draw]").forEach((r) => r.addEventListener("change", renderRoom));
// the settings change what a converted negative looks like: one shown as shot stays as it is
const developIfConverted = () => { if (room.converted.has(room.current)) develop(); };
for (const id of ["clip-shadows", "clip-highlights"]) {
  $(id).addEventListener("input", () => { if (room.converted.has(room.current)) developSoon(); });
}
// one adjustment of the negative shown is set to a value, from its slider, typed, or put
// back to none: kept with the negative, shown everywhere, and the positive made again
function adjustTo(key, value) {
  if (!room.converted.has(room.current)) return;
  const mine = { ...room.adjust.get(room.current) };
  const held = clamp(Math.round(Number(value)) || 0, -100, 100);
  if (held) mine[key] = held; else delete mine[key];
  if (Object.keys(mine).length) room.adjust.set(room.current, mine); else room.adjust.delete(room.current);
  renderRoom();
  developSoon();
}
for (const slider of ADJUSTS) {
  const key = slider.dataset.adjust;
  const typed = document.querySelector(`[data-adjust-value="${key}"]`);
  slider.addEventListener("input", () => adjustTo(key, slider.value));
  // back to no change with a double click
  slider.addEventListener("dblclick", () => adjustTo(key, 0));
  typed.addEventListener("input", () => { if (typed.value !== "" && typed.value !== "-") adjustTo(key, typed.value); });
  // leaving the field shows what was kept: a value out of range held, an empty one as 0
  typed.addEventListener("change", () => { typed.blur(); adjustTo(key, typed.value); });
  typed.addEventListener("blur", renderRoom);
  document.querySelector(`[data-adjust-reset="${key}"]`).addEventListener("click", () => adjustTo(key, 0));
}
$("adj-bw").addEventListener("change", (e) => {
  if (!room.converted.has(room.current)) return;
  const mine = { ...room.adjust.get(room.current) };
  if (e.target.checked) mine.black_and_white = true; else delete mine.black_and_white;
  if (Object.keys(mine).length) room.adjust.set(room.current, mine); else room.adjust.delete(room.current);
  renderRoom();
  developSoon();
});
// the negative shown turned a quarter, left or right: on the screen now, in the file saved
function turn(by) {
  const id = room.current;
  if (id == null) return;
  const turns = (turnsOf(id) + by + 4) % 4;
  if (turns) room.turns.set(id, turns); else room.turns.delete(id);
  drawPositive();
}
$("turn-left").addEventListener("click", () => turn(-1));
$("turn-right").addEventListener("click", () => turn(1));
$("crop-view").addEventListener("change", (e) => {
  room.cropView = e.target.checked;
  renderRoom();
  drawPositive();
});
$("adj-reset").addEventListener("click", () => {
  room.adjust.delete(room.current);
  renderRoom();
  developIfConverted();
});
$("convert-one").addEventListener("click", () => {
  const picked = pickedIds();
  if (picked.length) {
    const back = picked.every((id) => room.converted.has(id));
    for (const id of picked) if (back) room.converted.delete(id); else room.converted.add(id);
    // the one shown is among them, or the first of them is shown
    if (!picked.includes(room.current)) {
      selectNegative(picked[0]);
      return;
    }
  } else if (room.current == null) return;
  else if (room.converted.has(room.current)) room.converted.delete(room.current);
  else room.converted.add(room.current);
  renderRoom();
  develop();
});
$("pick-all").addEventListener("change", (e) => {
  room.selected = new Set(e.target.checked ? room.negatives.map((n) => n.id) : []);
  renderRoom();
});
$("recipe").addEventListener("submit", (e) => e.preventDefault());
$("clear-base").addEventListener("click", () => { room.base = null; renderRoom(); developIfConverted(); });
// this negative's own frame is forgotten, and the shared one serves it again; with none of
// its own, the shared one is forgotten
$("clear-frame").addEventListener("click", () => {
  if (room.frames.has(room.current)) room.frames.delete(room.current); else room.frame = null;
  renderRoom();
  developIfConverted();
});
// this negative's frame becomes the one shared by every negative without one of its own
$("share-frame").addEventListener("click", () => {
  const own = room.frames.get(room.current);
  if (!own) return;
  room.frame = own;
  room.frames.delete(room.current);
  renderRoom();
});
$("clear-greys").addEventListener("click", () => {
  room.greys = null;
  if (room.layers && room.layers.how === "greys") room.layers = null;
  renderRoom();
  developIfConverted();
});

// The colour layers' contrasts, solved from the greys picked: set for every negative. A
// pick the app refuses (bare film, say) is taken back.
async function solveLayers(id) {
  try {
    const solved = await api("POST", `/api/negatives/${id}/layers`, { recipe: recipeFor(id), greys: room.greys.areas });
    const negative = room.negatives.find((n) => n.id === id);
    room.layers = { rgb: solved.layers, how: "greys", from: negative ? negative.name : null };
  } catch (e) {
    if (room.greys) room.greys.areas.pop();
    if (room.greys && !room.greys.areas.length) room.greys = null;
    toast(e.message);
  }
  renderRoom();
  developIfConverted();
}

// The layers typed: both fields empty measures them on each negative again; one left
// empty keeps what was measured for it.
function layersTyped() {
  const [red, blue] = ["layer-red", "layer-blue"].map((id) => $(id).value.trim());
  if (!red && !blue) room.layers = null;
  else {
    const measured = room.report && room.report.layers_measured ? room.report.layers : [1, 1, 1];
    const value = (text, c) => clamp(Number(text) || measured[c], 0.5, 2);
    room.layers = { rgb: [value(red, 0), 1, value(blue, 2)], how: "hand", from: null };
  }
  renderRoom();
  developIfConverted();
}
for (const id of ["layer-red", "layer-blue"]) $(id).addEventListener("change", layersTyped);
$("layers-keep").addEventListener("click", () => {
  if (!room.report || !room.report.layers_measured) return;
  const negative = currentNegative();
  room.layers = { rgb: room.report.layers, how: "kept", from: negative ? negative.name : null };
  renderRoom();
  developIfConverted();
});
$("layers-auto").addEventListener("click", () => {
  room.layers = null;
  room.greys = null;
  renderRoom();
  developIfConverted();
});

// The grey picker: the next click on the positive sets warmth and tint so that what is
// under it comes out grey.
async function pickNeutral(id, area) {
  room.picking = false;
  try {
    const { warmth, tint } = await api("POST", `/api/negatives/${id}/neutral`, { recipe: recipeFor(id), area });
    const mine = { ...room.adjust.get(id) };
    for (const [key, v] of [["warmth", warmth], ["tint", tint]]) {
      const held = Math.round(v * 100);
      if (held) mine[key] = held; else delete mine[key];
    }
    if (Object.keys(mine).length) room.adjust.set(id, mine); else room.adjust.delete(id);
  } catch (e) {
    toast(e.message);
  }
  renderRoom();
  developIfConverted();
}
$("pick-grey").addEventListener("click", () => {
  if (!room.converted.has(room.current)) return;
  room.picking = !room.picking;
  renderRoom();
});
window.addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || !room.picking) return;
  room.picking = false;
  renderRoom();
});
document.querySelectorAll("[data-contrast]").forEach((b) =>
  b.addEventListener("click", () => adjustTo("contrast", Number(b.dataset.contrast))));

// ------------------------------------------------------------------ curves
// One curve per channel and one for all, each a list of points [x, y] from 0 to 1, flat
// before its first point and after its last; a straight one is not kept.
const CURVE_COLOURS = { red: "#ff453a", green: "#30d158", blue: "#0a84ff" };
const CURVE_PAD = 12; // in the canvas's own pixels
const STRAIGHT = [[0, 0], [1, 1]];
let curveDrag = null; // while a point is dragged: { channel, index, points }

function curveChannel() {
  return document.querySelector("input[name=curve-channel]:checked").value;
}

function curvePoints(channel) {
  const adjusted = room.adjust.get(room.current) || {};
  return ((adjusted.curves || {})[channel] || STRAIGHT).map((p) => [...p]);
}

// the curve through points as the conversion draws it: a monotone cubic, which never
// overshoots a point
function curveThrough(points) {
  const n = points.length;
  const x = points.map((p) => p[0]);
  const y = points.map((p) => p[1]);
  const d = x.slice(0, -1).map((_, k) => (y[k + 1] - y[k]) / (x[k + 1] - x[k]));
  const m = x.map((_, k) => (k === 0 ? d[0] : k === n - 1 ? d[n - 2]
    : d[k - 1] * d[k] <= 0 ? 0 : (d[k - 1] + d[k]) / 2));
  for (let k = 0; k < n - 1; k++) {
    if (d[k] === 0) {
      m[k] = 0;
      m[k + 1] = 0;
      continue;
    }
    const a = m[k] / d[k];
    const b = m[k + 1] / d[k];
    const r = a * a + b * b;
    if (r > 9) {
      const t = 3 / Math.sqrt(r);
      m[k] = t * a * d[k];
      m[k + 1] = t * b * d[k];
    }
  }
  return (v) => {
    if (v <= x[0]) return y[0];
    if (v >= x[n - 1]) return y[n - 1];
    let k = 0;
    while (x[k + 1] <= v) k++;
    const h = x[k + 1] - x[k];
    const t = (v - x[k]) / h;
    const t2 = t * t;
    const t3 = t2 * t;
    return clamp((2 * t3 - 3 * t2 + 1) * y[k] + (t3 - 2 * t2 + t) * h * m[k]
      + (-2 * t3 + 3 * t2) * y[k + 1] + (t3 - t2) * h * m[k + 1], 0, 1);
  };
}

function drawCurve(curves) {
  const canvas = $("curve");
  const ctx = canvas.getContext("2d");
  const side = canvas.width;
  const span = side - 2 * CURVE_PAD;
  const style = getComputedStyle(document.documentElement);
  const ink = style.getPropertyValue("--color-ink").trim() || "#fff";
  const rule = style.getPropertyValue("--color-rule").trim() || "#555";
  const at = ([x, y]) => [CURVE_PAD + x * span, side - CURVE_PAD - y * span];
  ctx.clearRect(0, 0, side, side);
  ctx.lineWidth = 1;
  ctx.strokeStyle = rule;
  ctx.beginPath();
  for (const q of [0.25, 0.5, 0.75]) {
    const [gx, gy] = at([q, q]);
    ctx.moveTo(gx, CURVE_PAD);
    ctx.lineTo(gx, side - CURVE_PAD);
    ctx.moveTo(CURVE_PAD, gy);
    ctx.lineTo(side - CURVE_PAD, gy);
  }
  ctx.stroke();
  ctx.setLineDash([6, 6]);
  ctx.beginPath();
  ctx.moveTo(...at([0, 0]));
  ctx.lineTo(...at([1, 1]));
  ctx.stroke();
  ctx.setLineDash([]);
  // the other curves faint, the one picked on top with its points
  const picked = curveChannel();
  for (const name of ["master", "red", "green", "blue"].filter((n) => n !== picked).concat(picked)) {
    if (name !== picked && !curves[name]) continue;
    const points = curves[name] || STRAIGHT;
    const f = curveThrough(points);
    ctx.globalAlpha = name === picked ? 1 : 0.35;
    ctx.strokeStyle = CURVE_COLOURS[name] || ink;
    ctx.lineWidth = name === picked ? 3 : 2;
    ctx.beginPath();
    for (let i = 0; i <= 200; i++) {
      const [cx, cy] = at([i / 200, f(i / 200)]);
      if (i) ctx.lineTo(cx, cy); else ctx.moveTo(cx, cy);
    }
    ctx.stroke();
    if (name === picked) {
      ctx.fillStyle = CURVE_COLOURS[name] || ink;
      for (const p of points) {
        ctx.beginPath();
        ctx.arc(...at(p), 7, 0, 2 * Math.PI);
        ctx.fill();
      }
    }
  }
  ctx.globalAlpha = 1;
}

// the curve of a channel set for the negative shown, and the positive made again
function setCurve(channel, points) {
  const id = room.current;
  if (!room.converted.has(id)) return;
  const mine = { ...room.adjust.get(id) };
  const curves = { ...(mine.curves || {}) };
  const straight = points.length === 2 && points.every((p, i) => p[0] === i && p[1] === i);
  if (straight) delete curves[channel]; else curves[channel] = points;
  if (Object.keys(curves).length) mine.curves = curves; else delete mine.curves;
  if (Object.keys(mine).length) room.adjust.set(id, mine); else room.adjust.delete(id);
  renderRoom();
  developSoon();
}

// where on the curve a pointer is, from 0 to 1 both ways
function curveXY(e) {
  const canvas = $("curve");
  const box = canvas.getBoundingClientRect();
  const span = canvas.width - 2 * CURVE_PAD;
  const cx = (e.clientX - box.left) / box.width * canvas.width;
  const cy = (e.clientY - box.top) / box.height * canvas.height;
  return [clamp((cx - CURVE_PAD) / span, 0, 1), clamp((canvas.height - CURVE_PAD - cy) / span, 0, 1)];
}

// the point under the pointer, within a few pixels of the screen: its index, or -1
function curvePointAt(points, [x, y]) {
  const near = 12 / $("curve").getBoundingClientRect().width;
  let found = -1;
  let best = near;
  points.forEach(([px, py], i) => {
    const d = Math.hypot(px - x, py - y);
    if (d < best) {
      best = d;
      found = i;
    }
  });
  return found;
}

const curveLocked = () => room.busy || !room.converted.has(room.current);
$("curve").addEventListener("pointerdown", (e) => {
  if (curveLocked() || e.button !== 0) return;
  const channel = curveChannel();
  const points = curvePoints(channel);
  const p = curveXY(e);
  let index = curvePointAt(points, p);
  if (index < 0) {
    // a new point between the two around it, never on top of either
    index = points.findIndex((q) => q[0] > p[0]);
    if (index <= 0 || p[0] - points[index - 1][0] < 0.02 || points[index][0] - p[0] < 0.02) return;
    points.splice(index, 0, p);
  }
  $("curve").setPointerCapture(e.pointerId);
  curveDrag = { channel, index, points };
  setCurve(channel, points.map((q) => [...q]));
});
$("curve").addEventListener("pointermove", (e) => {
  if (!curveDrag) return;
  // a press let go where the canvas did not hear it: the drag is over
  if (!e.buttons) {
    curveDrag = null;
    return;
  }
  const { channel, index, points } = curveDrag;
  const [x, y] = curveXY(e);
  const last = points.length - 1;
  // every point stays between its neighbours: the first one moved right clips the
  // shadows, the last one moved left the highlights
  const kept = clamp(x, index === 0 ? 0 : points[index - 1][0] + 0.01,
    index === last ? 1 : points[index + 1][0] - 0.01);
  points[index] = [kept, y];
  setCurve(channel, points.map((q) => [...q]));
});
for (const done of ["pointerup", "pointercancel", "lostpointercapture"]) {
  $("curve").addEventListener(done, () => { curveDrag = null; });
}
$("curve").addEventListener("dblclick", (e) => {
  if (curveLocked()) return;
  const channel = curveChannel();
  const points = curvePoints(channel);
  const index = curvePointAt(points, curveXY(e));
  if (index <= 0 || index >= points.length - 1) return;
  points.splice(index, 1);
  setCurve(channel, points);
});
$("curve-reset").addEventListener("click", () => setCurve(curveChannel(), STRAIGHT.map((p) => [...p])));
document.querySelectorAll("input[name=curve-channel]").forEach((r) => r.addEventListener("change", renderRoom));
$("add-negatives").addEventListener("click", () => $("raw-files").click());
$("raw-files").addEventListener("change", (e) => {
  const files = [...e.target.files];
  e.target.value = ""; // the same file can be added again after it was removed
  addNegatives(files);
});
$("save-one").addEventListener("click", () => room.current != null && saveNegatives([room.current]));
$("save-all").addEventListener("click", () => {
  const picked = pickedIds();
  saveNegatives(picked.length ? picked : room.negatives.map((n) => n.id));
});

// files dropped anywhere on the page, in a browser (the app's window tells the page itself)
const carriesFiles = (e) => !room.busy && e.dataTransfer
  && [...e.dataTransfer.types].includes("Files");
window.addEventListener("dragover", (e) => {
  if (!carriesFiles(e)) return;
  e.preventDefault();
  $("drop-here").hidden = false;
});
window.addEventListener("dragleave", (e) => { if (!e.relatedTarget) $("drop-here").hidden = true; });
window.addEventListener("drop", (e) => {
  $("drop-here").hidden = true;
  if (!carriesFiles(e)) return;
  e.preventDefault();
  if (mode !== "convert") setMode("convert");
  addNegatives([...e.dataTransfer.files]);
});

// what the app already holds, when the page is opened again
api("GET", "/api/negatives").then((held) => {
  room.negatives = held;
  if (held.length) selectNegative(held[0].id); else renderRoom();
}).catch(() => renderRoom());
try {
  if (localStorage.getItem("rollscan.mode") === "convert") setMode("convert");
} catch { /* no storage: the scan */ }

reload().then(listen);
