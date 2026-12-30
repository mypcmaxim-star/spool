#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agent;
mod chat;
mod lane;
mod proc;

use serde_json::{json, Value};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::{Arc, Mutex};
use tauri::Emitter;

#[derive(Default)]
pub struct Shared {
    pub messages: Vec<Value>,
    pub running: bool,
    pub abort: bool,
    pub current_pid: Option<u32>,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub workspace: String,
}

pub fn spool_dir() -> std::path::PathBuf {
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\Users\\Default".into());
    std::path::Path::new(&home).join(".spool")
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 3 && args[1] == "--ask" {
        chat::cli_ask(args[2..].join(" "));
        return;
    }
    let shared = Arc::new(Mutex::new(Shared::default()));
    tauri::Builder::default()
        .manage(shared.clone())
        .invoke_handler(tauri::generate_handler![send_message, stop_agent, get_state, clear_chat])
        .setup(move |app| {
            chat::bootstrap(&spool_dir());
            chat::load_session(shared.clone());
            let _ = app.emit("spool-event", json!({"type":"boot"}));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("spool failed to start");
}

#[tauri::command]
fn send_message(
    text: String,
    shared: tauri::State<Arc<Mutex<Shared>>>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    {
        let mut s = shared.lock().unwrap();
        if s.running {
            return Err("agent is already working - /stop first".into());
        }
        s.abort = false;
        s.running = true;
    }
    let sh = shared.inner().clone();
    chat::send_message(app, sh, text);
    Ok(())
}

#[tauri::command]
fn stop_agent(shared: tauri::State<Arc<Mutex<Shared>>>) {
    let mut s = shared.lock().unwrap();
    s.abort = true;
    if let Some(pid) = s.current_pid {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(0x0800_0000)
            .output();
    }
}

#[tauri::command]
fn get_state(shared: tauri::State<Arc<Mutex<Shared>>>) -> Value {
    let s = shared.lock().unwrap();
    let msgs: Vec<Value> = s
        .messages
        .iter()
        .filter(|m| {
            let r = m["role"].as_str().unwrap_or("");
            (r == "user" || r == "assistant") && m["content"].is_string()
        })
        .map(|m| json!({"role": m["role"], "content": m["content"]}))
        .collect();
    json!({
        "messages": msgs,
        "running": s.running,
        "tokens_in": s.tokens_in,
        "tokens_out": s.tokens_out,
        "workspace": s.workspace,
    })
}

#[tauri::command]
fn clear_chat(shared: tauri::State<Arc<Mutex<Shared>>>, app: tauri::AppHandle) {
    chat::clear(shared.inner().clone());
    let _ = app.emit("spool-event", json!({"type":"cleared"}));
}
