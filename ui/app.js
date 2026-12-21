const MOCK = {
  lane: "LANE IDLE · REQ 0/1 IN FLIGHT",
  stages: [
    {
      name: "spec",
      state: "ok",
      time: "3m 12s",
      report: "Scope locked: boot to ELF kernel entry, identity-mapped page tables, serial logging on COM1. Out of scope: userland, filesystem, net.",
      files: ["docs/spec.md"]
    },
    {
      name: "implement",
      state: "ok",
      time: "41m 05s",
      report: "Wrote boot.asm (multiboot header + stack), kmain.c with serial init, linker script at 1MB. 3 files, 212 lines. First build handed to build stage clean.",
      files: ["kernel/boot.asm", "kernel/kmain.c", "kernel/linker.ld"]
    },
    {
      name: "build",
      state: "fail",
      time: "6m 48s",
      report: "Build fails after ~1 min, reproducible across 9 attempts. Distilled from 47 lines of output per attempt:",
      error: "ld: kernel/kmain.o: in function `kmain': undefined reference to `serial_putc'\nld: note: symbol declared in serial.h, defined in serial.c - serial.c missing from build list\n(2 of 47 lines kept)",
      files: []
    },
    {
      name: "verify",
      state: "pend",
      time: null,
      report: null,
      files: []
    }
  ]
};

const TAGS = { ok: "OK", run: "RUN", fail: "FAIL", pend: "PEND" };
let sel = null;

function esc(x) {
  return String(x).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

function renderStages() {
  const wrap = document.getElementById("stages");
  wrap.innerHTML = "";
  MOCK.stages.forEach((s, i) => {
    const d = document.createElement("div");
    d.className = "stage " + s.state + (sel === i ? " sel" : "");
    let h = '<div class="row"><span class="tag">' + TAGS[s.state] + '</span>'
      + '<span class="sname">' + esc(s.name) + '</span>'
      + '<span class="meta">' + (s.time || "") + '</span></div>';
    if (s.state === "fail" && s.error) h += '<div class="err">' + esc(s.error) + '</div>';
    d.innerHTML = h;
    d.onclick = () => { sel = (sel === i ? null : i); render(); };
    wrap.appendChild(d);
  });
}

function renderDetail() {
  const t = document.getElementById("detail-title");
  const b = document.getElementById("detail");
  const s = sel == null ? null : MOCK.stages[sel];
  if (!s) {
    t.textContent = "REPORT";
    b.innerHTML = '<div class="empty">select a stage</div>';
    return;
  }
  t.textContent = "REPORT · " + s.name.toUpperCase();
  let h = "";
  if (s.report) h += '<div class="report">' + esc(s.report) + '</div>';
  if (s.files && s.files.length) {
    h += '<div class="files">' + s.files.map(f =>
      '<div class="file"><span>' + esc(f) + '</span><span class="note">on disk</span></div>'
    ).join("") + '</div>';
  }
  if (!h) h = '<div class="empty">nothing returned</div>';
  b.innerHTML = h;
}

function render() {
  document.getElementById("lane").textContent = MOCK.lane;
  renderStages();
  renderDetail();
}

render();
