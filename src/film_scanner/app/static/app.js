"use strict";

const FRAMES = {
  "35mm": [["standard", "Standard (36 × 24)"], ["panoramic", "Panoramic (65 × 24)"]],
  "120": [["6x45", "6 × 4.5"], ["6x6", "6 × 6"], ["6x7", "6 × 7"], ["6x9", "6 × 9"]],
};
const FORMAT_NAMES = {
  "35mm": "35mm standard", pano: "35mm panoramic",
  "6x45": "120, 6 × 4.5", "6x6": "120, 6 × 6", "6x7": "120, 6 × 7", "6x9": "120, 6 × 9",
};
const BUSY = { calibrating: "Calibrating…", shooting: "Taking a test shot…", testing: "Testing the motor and servo…",
  moving: "Moving the film…", scanning: "Scanning…" };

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
    showProblem(e.message);
    return null;
  }
}

function showProblem(text) {
  const why = $("why");
  why.textContent = text;
  why.classList.add("error");
}

async function reload() {
  try { render(await api("GET", "/api/state")); } catch (e) { showProblem("Lost contact with the app. Is it still running?"); }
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

// ------------------------------------------------------------------ drawing the page
function addLog(text) {
  const li = document.createElement("li");
  li.textContent = text;
  $("log").append(li);
  $("log").scrollTop = $("log").scrollHeight;
}

function showImage(version) {
  if (!version) return;
  const img = $("shot");
  img.src = `/api/image.jpg?v=${version}`;
  img.hidden = false;
  $("empty").hidden = true;
}

function fillFrames(film, selected) {
  const sel = $("frame");
  sel.replaceChildren(...FRAMES[film].map(([value, label]) => new Option(label, value, false, value === selected)));
}

function renderSettings(s) {
  const form = $("settings");
  if (form.contains(document.activeElement) && document.activeElement.tagName === "INPUT") return;
  $("film").value = s.film;
  fillFrames(s.film, s.frame);
  form.querySelector(`input[name=polarity][value=${s.polarity}]`).checked = true;
  $("name").value = s.name;
  $("out_dir").value = s.out_dir;
  $("frames").value = s.frames;
  $("start").value = s.start;
  const first = String(s.start).padStart(2, "0");
  $("file-example").textContent = `Files will be named ${s.name}_${first}.jpg, ${s.name}_${first}.raf…`;
}

function renderDevices(snap) {
  const cam = $("camera-status");
  cam.classList.toggle("on", !!snap.camera);
  const untested = snap.camera && !/X-T5/.test(snap.camera) ? " (untested: developed with the Fujifilm X-T5)" : "";
  cam.querySelector(".label").textContent = snap.camera ? `${snap.camera}${untested}` : "No camera found";
  const scanner = $("scanner-status");
  scanner.classList.toggle("on", !!snap.arduino);
  scanner.querySelector(".label").textContent = snap.arduino ? "Scanner on" : "No scanner found";
  const port = $("port");
  const options = snap.ports.map((p) => new Option(p.device, p.device, false, p.device === snap.arduino));
  if (!snap.ports.length) options.push(new Option("no ports", "", true, true));
  port.replaceChildren(...options);
  port.disabled = !snap.ports.length || !["idle", "error"].includes(snap.state);
}

function calibrationText(snap) {
  const cal = snap.calibration;
  const picked = FORMAT_NAMES[snap.settings.format];
  if (!cal) return ["Not calibrated yet. Load a strip with a frame roughly centered, then press Calibrate.", true];
  const date = new Date(cal.date).toLocaleDateString(undefined, { day: "numeric", month: "short" });
  if (cal.matches_selection === false) {
    return [`Calibrated for ${FORMAT_NAMES[cal.format] || cal.format}: recalibrate for ${picked}.`, true];
  }
  if (cal.format == null) return [`Calibrated on ${date} (format not recorded).`, false];
  return [`Calibrated for ${FORMAT_NAMES[cal.format] || cal.format}, ${date}.`, false];
}

// what each button needs, and the reason shown when it can't be used
function reasons(snap) {
  const busy = !["idle", "error", "waiting_for_user"].includes(snap.state);
  const paused = snap.state === "waiting_for_user";
  const noScanner = !snap.arduino && "Connect the scanner (Arduino), then press Refresh.";
  const noCamera = !snap.camera && "Connect the camera, then press Refresh.";
  const wait = (busy || paused) && "Wait for the current operation to finish.";
  return {
    transport: noScanner || (busy && "Wait for the current operation to finish."),
    "transport-test": noScanner || wait,
    "test-shot": noScanner || noCamera || wait,
    calibrate: noScanner || noCamera || wait,
    scan: noScanner || noCamera || wait || (!snap.calibration && "Calibrate first."),
  };
}

function render(snap) {
  state = snap;
  lastEventId = Math.max(lastEventId, snap.last_event_id);
  renderSettings(snap.settings);
  renderDevices(snap);

  const why = reasons(snap);
  for (const id of ["transport-test", "test-shot", "calibrate", "scan"]) {
    $(id).disabled = !!why[id];
    $(id).title = why[id] || "";
  }
  document.querySelectorAll("[data-move]").forEach((b) => { b.disabled = !!why.transport; });
  $("calibrate").textContent = snap.calibration ? "Recalibrate" : "Calibrate";

  const scanning = snap.state === "scanning" || snap.state === "waiting_for_user";
  $("scan").hidden = scanning;
  $("stop").hidden = !scanning;
  $("settings").querySelectorAll("input, select, button").forEach((el) => { el.disabled = scanning; });
  $("refresh").disabled = !["idle", "error"].includes(snap.state);

  const [calText, calWarn] = calibrationText(snap);
  $("calibration").textContent = calText;
  $("calibration").classList.toggle("warn", calWarn);

  const whyEl = $("why");
  whyEl.classList.toggle("error", snap.state === "error");
  if (snap.state === "error") whyEl.textContent = snap.message;
  else if (BUSY[snap.state]) whyEl.textContent = BUSY[snap.state];
  else if (snap.state === "idle") whyEl.textContent = why.scan || snap.message || "Ready.";
  else whyEl.textContent = "";

  $("pause").hidden = !snap.waiting;
  if (snap.waiting) $("pause-text").textContent = `Frame ${snap.waiting.n} wasn't found. Line it up with the arrows, then press Shoot it.`;

  const progress = snap.progress;
  $("progress").hidden = !progress;
  if (progress) {
    $("fill").style.width = `${Math.round((100 * progress.n) / progress.of)}%`;
    $("progress-text").textContent = `${progress.n} of ${progress.of} frames`;
    $("counter").hidden = !scanning;
    $("counter").textContent = `${progress.n} / ${progress.of}`;
  }
  if (snap.image_version && $("shot").hidden) showImage(snap.image_version);
}

// ------------------------------------------------------------------ settings
async function saveSetting(changes) {
  await act("PUT", "/api/settings", changes);
}

$("film").addEventListener("change", (e) => saveSetting({ film: e.target.value }));
$("frame").addEventListener("change", (e) => saveSetting({ frame: e.target.value }));
document.querySelectorAll("input[name=polarity]").forEach((r) =>
  r.addEventListener("change", (e) => saveSetting({ polarity: e.target.value })));
for (const id of ["name", "out_dir"]) {
  $(id).addEventListener("change", (e) => saveSetting({ [id]: e.target.value }));
}
for (const id of ["frames", "start"]) {
  $(id).addEventListener("change", (e) => saveSetting({ [id]: Number(e.target.value) }));
}
$("settings").addEventListener("submit", (e) => e.preventDefault());
$("port").addEventListener("change", (e) => act("POST", "/api/port", { port: e.target.value }));
$("refresh").addEventListener("click", () => act("POST", "/api/refresh"));
$("open-folder").addEventListener("click", () => act("POST", "/api/open-folder"));

// ------------------------------------------------------------------ actions
$("transport-test").addEventListener("click", () => act("POST", "/api/transport-test"));
$("test-shot").addEventListener("click", () => act("POST", "/api/test-shot"));
$("calibrate").addEventListener("click", () => act("POST", "/api/calibrate"));
$("scan").addEventListener("click", () => {
  const cal = state && state.calibration;
  if (cal && cal.matches_selection === false) {
    const ok = confirm(`The scanner is calibrated for ${FORMAT_NAMES[cal.format] || cal.format}, `
      + `but you picked ${FORMAT_NAMES[state.settings.format]}. Frames may not center well.\n\n`
      + "Scan anyway? (Cancel, then press Recalibrate, to fix it.)");
    if (!ok) return;
  }
  $("log").replaceChildren();
  act("POST", "/api/scan/start");
});
$("stop").addEventListener("click", () => act("POST", "/api/scan/stop"));
$("pause-stop").addEventListener("click", () => act("POST", "/api/scan/stop"));
$("shoot").addEventListener("click", () => act("POST", "/api/scan/shoot"));
document.querySelectorAll("[data-move]").forEach((b) => b.addEventListener("click", () =>
  act("POST", "/api/move", { size: b.dataset.move, direction: Number(b.dataset.dir) })));

$("quit").addEventListener("click", async () => {
  if (!confirm("Quit the scanner app? This releases the camera and the scanner.")) return;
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
  } catch (e) { showProblem(e.message); return; }
  $("folder-path").textContent = browsing.path;
  const items = [];
  if (browsing.parent) items.push(["⬑ Up one level", browsing.parent]);
  for (const name of browsing.folders) items.push([name, `${browsing.path}/${name}`]);
  $("folder-list").replaceChildren(...items.map(([label, target]) => {
    const li = document.createElement("li");
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = label;
    b.addEventListener("click", () => browse(target));
    li.append(b);
    return li;
  }));
}

$("browse").addEventListener("click", async () => {
  await browse($("out_dir").value);
  $("folders").showModal();
});
$("create-folder").addEventListener("click", async () => {
  const name = $("new-folder").value.trim();
  if (!name || !browsing) return;
  try {
    browsing = await api("POST", "/api/folders", { path: browsing.path, name });
    $("new-folder").value = "";
    await browse(`${browsing.path}/${name}`);
  } catch (e) { showProblem(e.message); }
});
$("use-folder").addEventListener("click", async () => {
  if (browsing) await saveSetting({ out_dir: browsing.path });
  $("folders").close();
});

reload().then(listen);
