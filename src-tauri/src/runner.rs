use crate::agent;
use crate::lane::{Ctx, Lane};
use crate::{spool_dir, Shared, StageView};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Mutex as SyncMutex};
use std::time::Instant;
use tauri::{AppHandle, Emitter};

#[derive(Clone)]
pub struct RunCtx {
    pub app: Option<AppHandle>,
    pub log: Arc<SyncMutex<Option<std::fs::File>>>,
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

pub fn load_config(dir: &PathBuf) -> Result<Lane, String> {
    let p = dir.join("config.json");
    let raw = std::fs::read_to_string(&p)
        .map_err(|_| "config.json missing in ~/.spool - needs base_url, api_key, model".to_string())?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    Ok(Lane {
        base: v["base_url"].as_str().unwrap_or("https://freeinference.org/v1").to_string(),
        key: v["api_key"].as_str().unwrap_or("").to_string(),
        model: v["model"].as_str().unwrap_or("glm-5.3-flash").to_string(),
    })
}

pub fn bootstrap(dir: &PathBuf) {
    let _ = std::fs::create_dir_all(dir.join("pipelines"));
    let _ = std::fs::create_dir_all(dir.join("agents"));
    let _ = std::fs::create_dir_all(dir.join("runs"));
    let toy = dir.join("pipelines").join("toy.json");
    if !toy.exists() {
        let ws = dir.join("workspace-toy");
        let _ = std::fs::create_dir_all(&ws);
        let cfg = json!({
            "name": "toy",
            "workspace": ws.to_string_lossy(),
            "stages": [
                {"name": "implement", "agent": "implement", "brief": "In the workspace, write hello.py that prints exactly: SPOOL OK"},
                {"name": "build", "agent": "build", "brief": "In the workspace, run: python hello.py\nVerify the output contains SPOOL OK. If the file is missing or broken, distill what is wrong - do not fix it yourself."}
            ]
        });
        let _ = std::fs::write(&toy, serde_json::to_string_pretty(&cfg).unwrap());
    }
}

pub fn run_ui(app: AppHandle, shared: Arc<Mutex<Shared>>, name: &str) {
    let dir = spool_dir();
    let log = Arc::new(SyncMutex::new(
        std::fs::File::create(dir.join("last-ui-run.log")).ok(),
    ));
    let ctx = RunCtx { app: Some(app), log };
    run_pipeline(ctx, shared, name);
}

pub fn run_cli(name: &str) {
    let dir = spool_dir();
    bootstrap(&dir);
    let log = Arc::new(SyncMutex::new(
        std::fs::File::create(dir.join("last-cli-run.log")).ok(),
    ));
    let ctx = RunCtx { app: None, log };
    let shared = Arc::new(Mutex::new(Shared::default()));
    run_pipeline(ctx, shared, name);
}

pub fn run_pipeline(ctx: RunCtx, shared: Arc<Mutex<Shared>>, name: &str) {
    let dir = spool_dir();
    let lane = match load_config(&dir) {
        Ok(l) => l,
        Err(e) => {
            ctx.emit(json!({"type":"run-finished","ok":false,"detail":e}));
            let mut s = shared.lock().unwrap();
            s.running = false;
            return;
        }
    };
    let ppath = dir.join("pipelines").join(format!("{}.json", name));
    let praw = match std::fs::read_to_string(&ppath) {
        Ok(r) => r,
        Err(e) => {
            ctx.emit(json!({"type":"run-finished","ok":false,"detail":format!("pipeline {} not loadable: {}", name, e)}));
            let mut s = shared.lock().unwrap();
            s.running = false;
            return;
        }
    };
    let spec: Value = match serde_json::from_str(&praw) {
        Ok(v) => v,
        Err(e) => {
            ctx.emit(json!({"type":"run-finished","ok":false,"detail":format!("pipeline {} invalid: {}", name, e)}));
            let mut s = shared.lock().unwrap();
            s.running = false;
            return;
        }
    };
    let ws = PathBuf::from(spec["workspace"].as_str().unwrap_or("."));
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let run_id = format!("{}-{}", stamp, name);
    let run_dir = dir.join("runs").join(&run_id);
    let _ = std::fs::create_dir_all(&run_dir);
    let logf = std::fs::File::create(run_dir.join("events.jsonl")).ok();
    {
        let mut lg = ctx.log.lock().unwrap();
        *lg = logf;
    }
    let empty: Vec<Value> = Vec::new();
    let stages_spec = spec["stages"].as_array().unwrap_or(&empty);
    let names: Vec<String> = stages_spec
        .iter()
        .map(|st| st["name"].as_str().unwrap_or("stage").to_string())
        .collect();
    {
        let mut s = shared.lock().unwrap();
        s.run_id = run_id.clone();
        s.pipeline = name.to_string();
        s.stages = names
            .iter()
            .map(|n| StageView {
                name: n.clone(),
                state: "pend".into(),
                report: String::new(),
                error: String::new(),
                time: String::new(),
            })
            .collect();
    }
    ctx.emit(json!({"type":"run-started","run":run_id,"pipeline":name,"stages":names}));

    for (idx, st) in stages_spec.iter().enumerate() {
        if shared.lock().unwrap().abort {
            break;
        }
        let sname = st["name"].as_str().unwrap_or("stage").to_string();
        let kind = st["agent"].as_str().unwrap_or("implement").to_string();
        let brief = st["brief"].as_str().unwrap_or("").to_string();
        set_state(&shared, idx, "run");
        ctx.emit(json!({"type":"stage-started","stage":sname,"index":idx}));

        let system = agent::prompt_for(&dir, &kind);
        let actx = Ctx {
            emit: Box::new({
                let c = ctx.clone();
                move |v| c.emit(v)
            }),
            pid: Box::new({
                let sh = shared.clone();
                move |p| {
                    sh.lock().unwrap().current_pid = p;
                }
            }),
            aborted: Box::new({
                let sh = shared.clone();
                move || sh.lock().unwrap().abort
            }),
        };
        let t0 = Instant::now();
        let out = agent::run(&lane, &actx, &ws, &system, &brief, 40);
        let secs = t0.elapsed().as_secs();
        let dur = format!("{}m {:02}s", secs / 60, secs % 60);

        let sdir = run_dir.join(&sname);
        let _ = std::fs::create_dir_all(&sdir);
        let _ = std::fs::write(sdir.join("report.md"), &out.report);

        if out.ok {
            set_state(&shared, idx, "ok");
            set_time(&shared, idx, &dur);
            set_report(&shared, idx, &out.report);
            ctx.emit(json!({"type":"stage-finished","stage":sname,"index":idx,"turns":out.turns,"secs":secs,"report":out.report}));
        } else {
            set_state(&shared, idx, "fail");
            set_time(&shared, idx, &dur);
            set_report(&shared, idx, &out.report);
            ctx.emit(json!({"type":"stage-failed","stage":sname,"index":idx,"turns":out.turns,"secs":secs,"report":out.report}));
            break;
        }
    }

    let aborted = shared.lock().unwrap().abort;
    ctx.emit(json!({"type":"run-finished","ok":!aborted}));
    let mut s = shared.lock().unwrap();
    s.running = false;
}

fn set_state(shared: &Arc<Mutex<Shared>>, idx: usize, state: &str) {
    let mut s = shared.lock().unwrap();
    if let Some(st) = s.stages.get_mut(idx) {
        st.state = state.to_string();
    }
}

fn set_time(shared: &Arc<Mutex<Shared>>, idx: usize, time: &str) {
    let mut s = shared.lock().unwrap();
    if let Some(st) = s.stages.get_mut(idx) {
        st.time = time.to_string();
    }
}

fn set_report(shared: &Arc<Mutex<Shared>>, idx: usize, report: &str) {
    let mut s = shared.lock().unwrap();
    if let Some(st) = s.stages.get_mut(idx) {
        st.report = report.to_string();
    }
}

pub fn load_latest(app: &AppHandle, shared: Arc<Mutex<Shared>>) {
    let runs = spool_dir().join("runs");
    let mut best: Option<PathBuf> = None;
    if let Ok(rd) = std::fs::read_dir(&runs) {
        for e in rd.flatten() {
            if e.path().is_dir() {
                let take = match &best {
                    None => true,
                    Some(b) => e.file_name() > b.file_name(),
                };
                if take {
                    best = Some(e.path());
                }
            }
        }
    }
    let dir = match best {
        Some(d) => d,
        None => return,
    };
    let raw = match std::fs::read_to_string(dir.join("events.jsonl")) {
        Ok(r) => r,
        Err(_) => return,
    };
    let mut stages: Vec<StageView> = Vec::new();
    let mut running = false;
    let mut run_id = String::new();
    let mut pipeline = String::new();
    for line in raw.lines() {
        let v: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => continue,
        };
        match v["type"].as_str().unwrap_or("") {
            "run-started" => {
                run_id = v["run"].as_str().unwrap_or("").to_string();
                pipeline = v["pipeline"].as_str().unwrap_or("").to_string();
                running = true;
                stages = v["stages"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .map(|n| StageView {
                                name: n.as_str().unwrap_or("stage").to_string(),
                                state: "pend".into(),
                                report: String::new(),
                                error: String::new(),
                                time: String::new(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
            }
            "stage-started" => {
                if let Some(i) = v["index"].as_u64() {
                    if let Some(st) = stages.get_mut(i as usize) {
                        st.state = "run".into();
                    }
                }
            }
            "stage-finished" => {
                if let Some(i) = v["index"].as_u64() {
                    let secs = v["secs"].as_u64().unwrap_or(0);
                    let dur = format!("{}m {:02}s", secs / 60, secs % 60);
                    if let Some(st) = stages.get_mut(i as usize) {
                        st.state = "ok".into();
                        st.time = dur;
                        st.report = v["report"].as_str().unwrap_or("").to_string();
                    }
                }
            }
            "stage-failed" => {
                if let Some(i) = v["index"].as_u64() {
                    let secs = v["secs"].as_u64().unwrap_or(0);
                    let dur = format!("{}m {:02}s", secs / 60, secs % 60);
                    if let Some(st) = stages.get_mut(i as usize) {
                        st.state = "fail".into();
                        st.time = dur;
                        st.report = v["report"].as_str().unwrap_or("").to_string();
                    }
                }
            }
            "run-finished" => {
                running = false;
            }
            _ => {}
        }
    }
    let _ = app;
    let mut s = shared.lock().unwrap();
    if stages.is_empty() {
        return;
    }
    s.run_id = run_id;
    s.pipeline = pipeline;
    s.stages = stages;
    s.running = running;
}
