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
    showStatus(e.message, true);
    return null;
  }
}

function showStatus(text, isError = false) {
  const el = $("status");
  el.textContent = text;
  el.classList.toggle("is-error", isError);
}

async function reload() {
  try { render(await api("GET", "/api/state")); }
  catch { showStatus("Lost contact with the app. Is it still running?", true); }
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
  const parts = path.split("/").filter(Boolean);
  return parts.length > 2 ? `…/${parts.slice(-2).join("/")}` : path;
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
}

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

// where on the picture the detector looks at (its own pixels) a pointer is
function pictureXY(e) {
  const canvas = $("live");
  const box = canvas.getBoundingClientRect();
  const clamp = (v, max) => Math.max(0, Math.min(max, Math.round(v)));
  return [
    clamp((e.clientX - box.left) / box.width * liveSize.w, liveSize.w),
    clamp((e.clientY - box.top) / box.height * liveSize.h, liveSize.h),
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
  for (const id of ["live", "live-status", "legend"]) $(id).hidden = false;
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
  for (const id of ["live", "live-note", "live-status"]) $(id).hidden = true;
  $("empty").hidden = false;
  $("legend").hidden = true;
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
    $("frames").value = s.frames;
    $("start").value = s.start;
  }
  for (const id of ["name", "frames", "start", "browse", "open-folder"]) $(id).disabled = locked;
  $("folder-path").textContent = shortPath(s.out_dir);
  $("folder-path").title = s.out_dir;
  const first = String(s.start).padStart(2, "0");
  $("file-example").textContent = `Files: ${s.name}_${first}.jpg, ${s.name}_${first}.raf…`;
}

function renderDevices(snap) {
  const cam = $("camera-status");
  cam.classList.toggle("is-on", !!snap.camera);
  const untested = snap.camera && !/X-T5/.test(snap.camera) ? " (untested)" : "";
  cam.querySelector(".device-state").textContent = snap.camera ? `${snap.camera}${untested}` : "Not found";
  cam.title = snap.camera ? snap.camera : "Connect the camera in tethered USB mode, then Refresh";

  const scanner = $("scanner-status");
  scanner.classList.toggle("is-on", !!snap.arduino);
  const port = $("port");
  const options = snap.ports.map((p) => new Option(p.device, p.device, false, p.device === snap.arduino));
  if (!snap.ports.length) options.push(new Option("Not found", "", true, true));
  else if (!snap.arduino) options.unshift(new Option("Not connected", "", true, true));
  port.replaceChildren(...options);
  port.disabled = !snap.ports.length || !IDLE_STATES.includes(snap.state);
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
  document.querySelectorAll("[data-move]").forEach((b) => { b.disabled = !snap.arduino || busy; });
  $("refresh").disabled = !IDLE_STATES.includes(snap.state);

  $("scan").hidden = scanning;
  $("stop").hidden = !scanning;

  $("calibration").textContent = cal.text;
  $("calibration").classList.toggle("is-warn", !cal.ok);
  $("setup-note").textContent = cal.short;
  $("setup-note").classList.toggle("is-warn", !cal.ok);
  if (!cal.ok && !$("setup").dataset.touched) $("setup").open = true;

  if (snap.state === "error") showStatus(snap.message, true);
  else if (snap.state === "shooting" && snap.live) showStatus("Checking the framing…");
  else if (BUSY[snap.state]) showStatus(BUSY[snap.state]);
  else if (snap.state === "waiting_for_user") {
    showStatus(snap.waiting && snap.waiting.kind === "film_base"
      ? "Waiting for you: go on with a guess of the film's base, or stop."
      : "Waiting for you to line up the frame.");
  }
  else if (snap.state === "idle") showStatus(snap.message || lastScanText(snap.progress));

  $("pause").hidden = !snap.waiting;
  if (snap.waiting) {
    const base = snap.waiting.kind === "film_base";
    $("pause-text").textContent = base
      ? "This film is clearer than the base measured at the calibration, so that measure is not this film's. "
        + "Go on with a guess of the base from each picture, or stop and calibrate again for this film."
      : `Frame ${snap.waiting.n} wasn't found. Line it up with the arrows below, then shoot it.`;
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
for (const id of ["frames", "start"]) {
  $(id).addEventListener("change", (e) => saveSetting({ [id]: Number(e.target.value) }));
}
$("settings").addEventListener("submit", (e) => e.preventDefault());
$("setup").addEventListener("toggle", () => { $("setup").dataset.touched = "1"; });
$("port").addEventListener("change", (e) => { if (e.target.value) act("POST", "/api/port", { port: e.target.value }); });
$("refresh").addEventListener("click", () => act("POST", "/api/refresh"));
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
    const ok = confirm(`The scanner is calibrated for ${FORMAT_NAMES[cal.format] || cal.format}, `
      + `but you picked ${FORMAT_NAMES[state.settings.format]}. Frames may not center well.\n\n`
      + "Scan anyway? (Cancel, then Calibrate again in Setup, to fix it.)");
    if (!ok) return;
  }
  const snap = await act("POST", "/api/scan/start");
  if (snap) $("log").replaceChildren();
});
$("stop").addEventListener("click", () => act("POST", "/api/scan/stop"));
$("pause-stop").addEventListener("click", () => act("POST", "/api/scan/stop"));
$("shoot").addEventListener("click", () => act("POST", "/api/scan/shoot"));
document.querySelectorAll("[data-move]").forEach((b) => b.addEventListener("click", () =>
  act("POST", "/api/move", { size: b.dataset.move, direction: Number(b.dataset.dir) })));

// arrow keys move the film when nothing else wants them
document.addEventListener("keydown", (e) => {
  if (e.target.closest("input, select, textarea, dialog")) return;
  if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
  const size = e.shiftKey ? "big" : "small";
  const dir = e.key === "ArrowRight" ? "1" : "-1";
  const btn = document.querySelector(`[data-move="${size}"][data-dir="${dir}"]`);
  if (btn && !btn.disabled) { e.preventDefault(); btn.click(); }
});

$("quit").addEventListener("click", async () => {
  if (!confirm("Quit Rollscan? This releases the camera and the scanner.")) return;
  const res = await act("POST", "/api/quit");
  if (res) {
    if (events) events.close();       // lets the app shut down right away
    $("stopped").hidden = false;
  }
});

// ------------------------------------------------------------------ folder browser
let browsing = null;

async function browse(path) {
  try {
    browsing = await api("GET", `/api/folders${path ? `?path=${encodeURIComponent(path)}` : ""}`);
  } catch (e) { showStatus(e.message, true); return; }
  $("dialog-path").textContent = browsing.path;
  const items = [];
  if (browsing.parent) items.push(["up", "Up one level", browsing.parent]);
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

$("browse").addEventListener("click", async () => {
  await browse(state ? state.settings.out_dir : "");
  $("folders").showModal();
});
$("create-folder").addEventListener("click", async () => {
  const name = $("new-folder").value.trim();
  if (!name || !browsing) return;
  try {
    await api("POST", "/api/folders", { path: browsing.path, name });
    $("new-folder").value = "";
    await browse(`${browsing.path}/${name}`);
  } catch (e) { showStatus(e.message, true); }
});
$("use-folder").addEventListener("click", async () => {
  if (browsing) await saveSetting({ out_dir: browsing.path });
  $("folders").close();
});

reload().then(listen);
