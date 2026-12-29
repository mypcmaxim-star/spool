#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agent;
mod lane;
mod proc;
mod runner;

use serde_json::json;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::{Arc, Mutex};

#[derive(Clone, serde::Serialize)]
pub struct StageView {
    pub name: String,
    pub state: String,
    pub report: String,
    pub error: String,
    pub time: String,
}

#[derive(Default)]
pub struct Shared {
    pub run_id: String,
    pub pipeline: String,
    pub stages: Vec<StageView>,
    pub running: bool,
    pub abort: bool,
    pub current_pid: Option<u32>,
}

pub fn spool_dir() -> std::path::PathBuf {
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\Users\\Default".into());
    std::path::Path::new(&home).join(".spool")
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 3 && args[1] == "--run" {
        runner::run_cli(&args[2]);
        return;
    }
    let shared = Arc::new(Mutex::new(Shared::default()));
    tauri::Builder::default()
        .manage(shared.clone())
        .invoke_handler(tauri::generate_handler![start_run, get_run_state, stop_run])
        .setup(move |app| {
            runner::bootstrap(&spool_dir());
            runner::load_latest(&app.handle().clone(), shared.clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("spool failed to start");
}

#[tauri::command]
fn start_run(
    name: String,
    shared: tauri::State<Arc<Mutex<Shared>>>,
    app: tauri::AppHandle,
) -> Result<String, String> {
    {
        let mut s = shared.lock().unwrap();
        if s.running {
            return Err("a run is already active".into());
        }
        s.abort = false;
        s.running = true;
    }
    let sh = shared.inner().clone();
    let nm = name.clone();
    std::thread::spawn(move || {
        runner::run_ui(app, sh, &nm);
    });
    Ok(name)
}

#[tauri::command]
fn get_run_state(shared: tauri::State<Arc<Mutex<Shared>>>) -> serde_json::Value {
    let s = shared.lock().unwrap();
    json!({
        "run_id": s.run_id,
        "pipeline": s.pipeline,
        "running": s.running,
        "stages": s.stages,
    })
}

#[tauri::command]
fn stop_run(shared: tauri::State<Arc<Mutex<Shared>>>) {
    let mut s = shared.lock().unwrap();
    s.abort = true;
    if let Some(pid) = s.current_pid {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(0x0800_0000)
            .output();
    }
}
