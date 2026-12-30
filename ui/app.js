let messages = [];
let notes = [];
let busy = false;
let busyT0 = 0;
let busyTimer = null;
let taskLabel = null;

function esc(x) {
  return String(x).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

function fmtSecs(s) {
  s = Number(s) || 0;
  return Math.floor(s / 60) + "m " + String(s % 60).padStart(2, "0") + "s";
}

function render() {
  const chat = document.getElementById("chat");
  let h = "";
  let ni = 0;
  messages.forEach((m, idx) => {
    if (m.role === "user") {
      h += '<div class="bubble user">' + esc(m.content) + '</div>';
    } else if (m.role === "assistant") {
      h += '<div class="bubble">' + esc(m.content) + '</div>';
    } else if (m.role === "note") {
      h += '<div class="taskline">' + esc(m.content) + '</div>';
    }
    while (ni < notes.length && notes[ni].at === idx + 1) {
      h += '<div class="taskline">' + esc(notes[ni].text) + '</div>';
      ni += 1;
    }
  });
  while (ni < notes.length) {
    h += '<div class="taskline">' + esc(notes[ni].text) + '</div>';
    ni += 1;
  }
  if (busy) {
    const secs = Math.floor((Date.now() - busyT0) / 1000);
    h += '<div class="working">Working for ' + secs + 's</div>';
    h += '<div class="activity"><span class="ic"><i data-lucide="loader-circle"></i></span><span>'
      + esc(taskLabel || 'Considering next steps') + '</span></div>';
  }
  chat.innerHTML = h;
  lucide.createIcons();
  chat.scrollTop = chat.scrollHeight;
}

function setBusy(on) {
  busy = on;
  if (on) {
    busyT0 = Date.now();
    if (!busyTimer) {
      busyTimer = setInterval(() => {
        const el = document.querySelector(".working");
        if (el && busy) el.textContent = "Working for " + Math.floor((Date.now() - busyT0) / 1000) + "s";
      }, 500);
    }
  } else {
    taskLabel = null;
    if (busyTimer) { clearInterval(busyTimer); busyTimer = null; }
  }
  render();
}

function setLane(text) {
  document.getElementById("lane").textContent = text;
}

function applyEvent(ev) {
  if (ev.type === "user-message") {
    messages.push({ role: "user", content: ev.content });
    notes = [];
  } else if (ev.type === "assistant-message") {
    messages.push({ role: "assistant", content: ev.content });
  } else if (ev.type === "agent-stopped") {
    messages.push({ role: "note", content: "stopped · " + String(ev.detail || "").slice(0, 80) });
  } else if (ev.type === "busy") {
    setBusy(!!ev.on);
    if (ev.on) setLane("REQ 1/1 IN FLIGHT"); else setLane("LANE IDLE");
    return;
  } else if (ev.type === "task-started") {
    taskLabel = "subagent · " + (ev.brief || "working");
  } else if (ev.type === "task-finished") {
    taskLabel = null;
    notes.push({ at: messages.length, text: "task done · " + ev.turns + " turns · " + fmtSecs(ev.secs) + (ev.ok ? "" : " · failed") });
  } else if (ev.type === "lane-retry") {
    setLane("REQ 1/1 · RETRY " + ev.attempt + " IN " + ev.delay + "s");
    return;
  } else if (ev.type === "lane-error") {
    setLane("ERR · " + String(ev.detail || "").slice(0, 60));
    return;
  } else if (ev.type === "tokens") {
    return;
  } else if (ev.type === "cleared") {
    messages = [];
    notes = [];
  } else {
    return;
  }
  render();
}

function updateTokens(tin, tout) {
  document.getElementById("tin").textContent = Number(tin) || 0;
  document.getElementById("tout").textContent = Number(tout) || 0;
}

function initTauri() {
  if (!window.__TAURI__ || !window.__TAURI__.core) return;
  const { invoke } = window.__TAURI__.core;
  const { listen } = window.__TAURI__.event;
  invoke("get_state").then(state => {
    messages = (state.messages || []).map(m => ({ role: m.role, content: m.content }));
    updateTokens(state.tokens_in, state.tokens_out);
    if (state.workspace) {
      document.getElementById("ws-path").textContent = state.workspace;
      document.getElementById("crumb-ws").textContent = state.workspace.split("\\").pop().split("/").pop() || state.workspace;
    }
    render();
  }).catch(() => {});
  listen("spool-event", e => {
    if (e.payload && e.payload.type === "tokens") { updateTokens(e.payload.in, e.payload.out); return; }
    applyEvent(e.payload);
  }).catch(() => {});
  const input = document.getElementById("cmdin");
  input.addEventListener("keydown", e => {
    if (e.key !== "Enter") return;
    const v = input.value.trim();
    if (!v || busy) return;
    input.value = "";
    invoke("send_message", { text: v }).catch(err => setLane("ERR · " + String(err).slice(0, 60)));
  });
  document.getElementById("stopbtn").addEventListener("click", () => {
    invoke("stop_agent").catch(() => {});
  });
  document.getElementById("newchat").addEventListener("click", () => {
    invoke("clear_chat").catch(() => {});
  });
}

render();
initTauri();
