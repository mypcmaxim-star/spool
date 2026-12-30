use crate::agent;
use crate::lane::{Ctx, Lane};
use crate::spool_dir;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::{AppHandle, Emitter};

#[derive(Clone)]
pub struct RunCtx {
    pub app: Option<AppHandle>,
    pub log: Arc<Mutex<Option<std::fs::File>>>,
}

impl RunCtx {
    pub fn emit(&self, v: Value) {
        if let Some(l) = self.log.lock().unwrap().as_mut() {
            use std::io::Write;
            let _ = writeln!(l, "{}", v);
        }
        if let Some(a) = &self.app {
            let _ = a.emit("spool-event", v);
        }
    }
}

pub struct Config {
    pub lane: Lane,
    pub workspace: PathBuf,
}

pub fn load_config(dir: &PathBuf) -> Result<Config, String> {
    let p = dir.join("config.json");
    let raw = std::fs::read_to_string(&p)
        .map_err(|_| "config.json missing in ~/.spool - needs base_url, api_key, model, workspace".to_string())?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let ws = v["workspace"].as_str().unwrap_or("").to_string();
    let workspace = if ws.is_empty() { dir.join("workspace") } else { PathBuf::from(ws) };
    Ok(Config {
        lane: Lane {
            base: v["base_url"].as_str().unwrap_or("https://freeinference.org/v1").to_string(),
            key: v["api_key"].as_str().unwrap_or("").to_string(),
            model: v["model"].as_str().unwrap_or("glm-5.3-flash").to_string(),
        },
        workspace,
    })
}

pub fn bootstrap(dir: &PathBuf) {
    let _ = std::fs::create_dir_all(dir.join("agents"));
    let ws_default = load_config(dir).map(|c| c.workspace).unwrap_or(dir.join("workspace"));
    let _ = std::fs::create_dir_all(ws_default);
}

fn open_events(dir: &PathBuf) -> Option<std::fs::File> {
    std::fs::OpenOptions::new().create(true).append(true).open(dir.join("events.jsonl")).ok()
}

pub fn load_session(shared: Arc<Mutex<crate::Shared>>) {
    let dir = spool_dir();
    let ws = load_config(&dir)
        .map(|c| c.workspace.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut s = shared.lock().unwrap();
    s.workspace = ws;
    if let Ok(raw) = std::fs::read_to_string(dir.join("session.json")) {
        if let Ok(v) = serde_json::from_str::<Value>(&raw) {
            s.messages = v["messages"].as_array().cloned().unwrap_or_default();
            s.tokens_in = v["tokens_in"].as_u64().unwrap_or(0);
            s.tokens_out = v["tokens_out"].as_u64().unwrap_or(0);
        }
    }
}

fn save_session(shared: &Arc<Mutex<crate::Shared>>) {
    let s = shared.lock().unwrap();
    let v = json!({"messages": s.messages, "tokens_in": s.tokens_in, "tokens_out": s.tokens_out});
    drop(s);
    let _ = std::fs::write(spool_dir().join("session.json"), serde_json::to_string(&v).unwrap_or_default());
}

pub fn run_conversation(ctx_run: RunCtx, shared: Arc<Mutex<crate::Shared>>, text: String) {
    let dir = spool_dir();
    let cfg = match load_config(&dir) {
        Ok(c) => c,
        Err(e) => {
            ctx_run.emit(json!({"type":"lane-error","detail":e}));
            let mut s = shared.lock().unwrap();
            s.running = false;
            return;
        }
    };
    {
        let mut s = shared.lock().unwrap();
        s.messages.push(json!({"role":"user","content":text}));
    }
    save_session(&shared);
    ctx_run.emit(json!({"type":"user-message","content":text}));
    ctx_run.emit(json!({"type":"busy","on":true}));

    let system = agent::prompt_for(&dir, "main");
    let mut msgs: Vec<Value> = shared.lock().unwrap().messages.clone();
    msgs.insert(0, json!({"role":"system","content":system}));

    let actx = Ctx {
        emit: {
            let c = ctx_run.clone();
            Box::new(move |v| c.emit(v))
        },
        pid: {
            let sh = shared.clone();
            Box::new(move |p| {
                sh.lock().unwrap().current_pid = p;
            })
        },
        aborted: {
            let sh = shared.clone();
            Box::new(move || sh.lock().unwrap().abort)
        },
        tokens: {
            let sh = shared.clone();
            let c = ctx_run.clone();
            Box::new(move |i, o| {
                {
                    let mut s = sh.lock().unwrap();
                    s.tokens_in += i;
                    s.tokens_out += o;
                }
                c.emit(json!({"type":"tokens","in":i,"out":o}));
            })
        },
    };

    let task_fn = |brief: &str| run_subagent(&cfg.lane, &actx, &dir, &cfg.workspace, brief);
    let (final_text, _turns, ok) = agent::core(
        &cfg.lane,
        &actx,
        &cfg.workspace,
        &mut msgs,
        &agent::tools_for(true),
        agent::MAIN_MAX_TURNS,
        Some(&task_fn),
    );

    if ok && !final_text.is_empty() {
        msgs.push(json!({"role":"assistant","content":final_text}));
    }
    let saved: Vec<Value> = if msgs.len() > 1 && msgs[0]["role"] == "system" {
        msgs[1..].to_vec()
    } else {
        msgs.clone()
    };
    {
        let mut s = shared.lock().unwrap();
        s.messages = saved;
    }
    save_session(&shared);

    if ok && !final_text.is_empty() {
        ctx_run.emit(json!({"type":"assistant-message","content":final_text}));
    } else if !ok {
        ctx_run.emit(json!({"type":"agent-stopped","detail":final_text}));
    }
    ctx_run.emit(json!({"type":"busy","on":false}));
}

fn run_subagent(lane: &Lane, ctx: &Ctx, dir: &PathBuf, ws: &PathBuf, brief: &str) -> String {
    let t0 = Instant::now();
    let preview: String = brief.chars().take(80).collect();
    (ctx.emit)(json!({"type":"task-started","brief":preview}));
    let system = agent::prompt_for(dir, "subagent");
    let mut msgs = vec![
        json!({"role":"system","content":system}),
        json!({"role":"user","content":brief}),
    ];
    let (report, turns, ok) = agent::core(lane, ctx, ws, &mut msgs, &agent::tools_for(false), agent::SUB_MAX_TURNS, None);
    let secs = t0.elapsed().as_secs();
    let rc: String = report.chars().take(1200).collect();
    (ctx.emit)(json!({"type":"task-finished","turns":turns,"secs":secs,"ok":ok,"report":rc}));
    report
}

pub fn send_message(app: AppHandle, shared: Arc<Mutex<crate::Shared>>, text: String) {
    let dir = spool_dir();
    let log = Arc::new(Mutex::new(open_events(&dir)));
    let ctx_run = RunCtx { app: Some(app), log };
    run_conversation(ctx_run, shared, text);
}

pub fn cli_ask(text: String) {
    let dir = spool_dir();
    bootstrap(&dir);
    let log = Arc::new(Mutex::new(open_events(&dir)));
    let ctx_run = RunCtx { app: None, log };
    let shared = Arc::new(Mutex::new(crate::Shared::default()));
    run_conversation(ctx_run, shared.clone(), text);
    let s = shared.lock().unwrap();
    let last = s
        .messages
        .iter()
        .rev()
        .find(|m| m["role"] == "assistant")
        .and_then(|m| m["content"].as_str())
        .unwrap_or("(no answer)");
    let _ = std::fs::write(dir.join("last-ask.md"), last);
}

pub fn clear(shared: Arc<Mutex<crate::Shared>>) {
    {
        let mut s = shared.lock().unwrap();
        s.messages.clear();
    }
    let _ = std::fs::remove_file(spool_dir().join("session.json"));
}
