const TAGS = { ok: "OK", run: "RUN", fail: "FAIL", pend: "PEND" };
let sel = 3;
let laneBusy = false;

function esc(x) {
  return String(x).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

function stageMark(s) {
  if (s.state === "run") return '<span class="ic"><i data-lucide="loader-circle"></i></span>';
  return '<span class="dot ' + s.state + '"></span>';
}

function fmtTime(secs) {
  const s = Number(secs) || 0;
  return Math.floor(s / 60) + "m " + String(s % 60).padStart(2, "0") + "s";
}

function renderStages() {
  const wrap = document.getElementById("stages");
  wrap.innerHTML = '<div class="label">PIPELINE</div>';
  MOCK.stages.forEach((s, i) => {
    const d = document.createElement("div");
    d.className = "stage" + (sel === i ? " on" : "");
    const t = s.state === "run" ? "working" : (s.time || "");
    let h = '<div class="srow">' + stageMark(s)
      + '<span class="sname">' + esc(s.name) + '</span>'
      + '<span class="t">' + esc(t) + '</span></div>';
    if (s.state === "fail" && s.error) h += '<div class="err">' + esc(s.error) + '</div>';
    d.innerHTML = h;
    d.onclick = () => { sel = (sel === i ? -1 : i); render(); };
    wrap.appendChild(d);
  });
}

function renderDetail() {
  const b = document.getElementById("detail");
  const s = (sel < 0 || sel >= MOCK.stages.length) ? null : MOCK.stages[sel];
  if (!s) {
    b.innerHTML = '<div class="label">REPORT</div><div class="empty">select a stage</div>';
    return;
  }
  let h = '<div class="label">REPORT · ' + esc(s.name.toUpperCase()) + '</div>';
  if (s.report) h += '<div class="report">' + esc(s.report) + '</div>';
  if (s.files && s.files.length) {
    h += '<div class="files"><div class="label">HANDOFF FILES</div>'
      + s.files.map(f =>
        '<div class="file"><i data-lucide="file"></i><span>' + esc(f) + '</span><span class="note">on disk</span></div>'
      ).join("") + '</div>';
  }
  b.innerHTML = h;
}

function render() {
  document.getElementById("tab-name").textContent = MOCK.pipeline || "pipeline";
  document.getElementById("crumb-run").textContent = MOCK.run_id || "no run yet";
  const lane = document.getElementById("lane");
  lane.textContent = laneBusy ? "REQ 1/1 IN FLIGHT" : (MOCK.lane || "LANE IDLE");
  renderStages();
  renderDetail();
  lucide.createIcons();
}

function applyEvent(ev) {
  const stages = MOCK.stages;
  if (ev.type === "run-started") {
    MOCK.run_id = ev.run || "";
    MOCK.pipeline = ev.pipeline || "";
    MOCK.stages = (ev.stages || []).map(n => ({ name: n, state: "pend", report: "", error: "", time: "", files: [] }));
    sel = -1;
    laneBusy = true;
  } else if (ev.type === "stage-started") {
    if (stages[ev.index]) stages[ev.index].state = "run";
  } else if (ev.type === "stage-finished") {
    if (stages[ev.index]) {
      stages[ev.index].state = "ok";
      stages[ev.index].time = fmtTime(ev.secs);
      stages[ev.index].report = ev.report || "";
      sel = ev.index;
    }
  } else if (ev.type === "stage-failed") {
    if (stages[ev.index]) {
      stages[ev.index].state = "fail";
      stages[ev.index].time = fmtTime(ev.secs);
      stages[ev.index].report = ev.report || "";
      stages[ev.index].error = String(ev.report || "").split("\n").slice(0, 6).join("\n");
      sel = ev.index;
    }
    laneBusy = false;
  } else if (ev.type === "run-finished") {
    laneBusy = false;
    if (ev.detail) setLane("ERR · " + String(ev.detail).slice(0, 60));
  } else if (ev.type === "lane-retry") {
    setLane("REQ 1/1 · RETRY " + ev.attempt + " IN " + ev.delay + "s");
    return;
  } else {
    return;
  }
  render();
}

function setLane(text) {
  const lane = document.getElementById("lane");
  lane.textContent = text;
}

function initTauri() {
  if (!window.__TAURI__ || !window.__TAURI__.core) return;
  const { invoke } = window.__TAURI__.core;
  const { listen } = window.__TAURI__.event;
  invoke("get_run_state").then(state => {
    if (state && state.stages && state.stages.length) {
      MOCK.stages = state.stages;
      MOCK.run_id = state.run_id;
      MOCK.pipeline = state.pipeline;
      laneBusy = !!state.running;
      sel = -1;
      render();
    }
  }).catch(() => {});
  listen("spool-event", e => applyEvent(e.payload)).catch(() => {});
  const input = document.getElementById("cmdin");
  input.addEventListener("keydown", e => {
    if (e.key !== "Enter") return;
    const v = input.value.trim();
    input.value = "";
    if (v.startsWith("/run ")) {
      const name = v.slice(5).trim();
      invoke("start_run", { name }).catch(err => setLane("ERR · " + String(err).slice(0, 60)));
    } else if (v === "/stop") {
      invoke("stop_run").catch(() => {});
    }
  });
  document.getElementById("stopbtn").addEventListener("click", () => {
    invoke("stop_run").catch(() => {});
  });
}

const MOCK = {
  lane: "LANE IDLE",
  run_id: "",
  pipeline: "",
  stages: [
    { name: "spec", state: "ok", time: "3m 12s", report: "Scope locked: boot to ELF kernel entry, identity-mapped page tables, serial logging on COM1. Out of scope: userland, filesystem, net.", files: ["docs/spec.md"] },
    { name: "implement", state: "ok", time: "41m 05s", report: "Wrote boot.asm (multiboot header + stack), kmain.c with serial init, linker script at 1MB. 3 files, 212 lines. Handed to build stage clean.", files: ["kernel/boot.asm", "kernel/kmain.c", "kernel/linker.ld"] },
    { name: "build", state: "fail", time: "6m 48s", report: "Build fails after ~1 min, reproducible across 9 attempts. Distilled from 47 lines of output per attempt:", error: "ld: kernel/kmain.o: in function `kmain': undefined reference to `serial_putc'\nld: note: symbol declared in serial.h, defined in serial.c - serial.c missing from build list\n(2 of 47 lines kept)", files: [] },
    { name: "fix", state: "run", time: "2m 14s", report: "Fed back from the build failure: adding serial.c to KERNEL_SRCS and rebuilding. Attempt 2. Context is fresh - build history is not carried.", files: ["kernel/Makefile"] },
    { name: "verify", state: "pend", time: null, report: null, files: [] }
  ]
};

render();
initTauri();
