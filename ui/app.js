const MOCK = {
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
      report: "Wrote boot.asm (multiboot header + stack), kmain.c with serial init, linker script at 1MB. 3 files, 212 lines. Handed to build stage clean.",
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
      name: "fix",
      state: "run",
      time: "2m 14s",
      report: "Fed back from the build failure: adding serial.c to KERNEL_SRCS and rebuilding. Attempt 2. Context is fresh - build history is not carried.",
      files: ["kernel/Makefile"]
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

let sel = 3;

function esc(x) {
  return String(x).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

function stageMark(s) {
  if (s.state === "run") return '<span class="ic"><i data-lucide="loader-circle"></i></span>';
  return '<span class="dot ' + s.state + '"></span>';
}

function renderStages() {
  const wrap = document.getElementById("stages");
  wrap.innerHTML = '<div class="label">PIPELINE</div>';
  MOCK.stages.forEach((s, i) => {
    const d = document.createElement("div");
    d.className = "stage" + (sel === i ? " on" : "");
    const t = s.state === "run" ? "working · " + (s.time || "") : (s.time || "");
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
  const s = sel < 0 ? null : MOCK.stages[sel];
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
  renderStages();
  renderDetail();
  lucide.createIcons();
}

render();
