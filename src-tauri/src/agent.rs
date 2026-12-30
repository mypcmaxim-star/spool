use crate::lane::{Ctx, Lane};
use crate::proc;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const MAIN_MAX_TURNS: u32 = 80;
pub const SUB_MAX_TURNS: u32 = 40;

pub fn prompt_for(dir: &Path, kind: &str) -> String {
    let p = dir.join("agents").join(format!("{}.md", kind));
    match std::fs::read_to_string(p) {
        Ok(s) => s,
        Err(_) => embedded(kind).to_string(),
    }
}

fn embedded(kind: &str) -> &'static str {
    match kind {
        "main" => include_str!("../prompts/main.md"),
        _ => include_str!("../prompts/subagent.md"),
    }
}

pub fn tools_for(with_task: bool) -> Value {
    let mut t = vec![
        json!({"type":"function","function":{"name":"run_cmd","description":"Run a shell command in the workspace via cmd /C. Output is tail-capped.","parameters":{"type":"object","properties":{"cmd":{"type":"string"},"timeout_secs":{"type":"integer"}},"required":["cmd"]}}}),
        json!({"type":"function","function":{"name":"read_file","description":"Read a workspace file as text.","parameters":{"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}}}),
        json!({"type":"function","function":{"name":"write_file","description":"Write or overwrite a workspace file.","parameters":{"type":"object","properties":{"path":{"type":"string"},"content":{"type":"string"}},"required":["path","content"]}}}),
        json!({"type":"function","function":{"name":"list_dir","description":"List a workspace directory.","parameters":{"type":"object","properties":{"path":{"type":"string"}},"required":[]}}}),
    ];
    if with_task {
        t.push(json!({"type":"function","function":{"name":"task","description":"Spawn a fresh subagent to handle a self-contained chunk of work. It sees only the brief you write; its final message comes back as the result. Use for builds, repetitive retries, sweeping edits, or exploration that would flood this context.","parameters":{"type":"object","properties":{"brief":{"type":"string","description":"Everything the subagent needs: exact paths, the task, constraints, what to report back."}},"required":["brief"]}}}));
    }
    json!(t)
}

pub fn core(
    lane: &Lane,
    ctx: &Ctx,
    ws: &Path,
    messages: &mut Vec<Value>,
    tools: &Value,
    max_turns: u32,
    on_task: Option<&dyn Fn(&str) -> String>,
) -> (String, u32, bool) {
    let mut turns = 0u32;
    while turns < max_turns {
        if (ctx.aborted)() {
            return ("ABORTED".into(), turns, false);
        }
        turns += 1;
        (ctx.emit)(json!({"type":"turn","turn":turns}));
        let msg = match lane.chat(messages, tools, ctx) {
            Ok(m) => m,
            Err(e) => return (format!("agent failed: {}", e), turns, false),
        };
        let calls = msg["tool_calls"].as_array().cloned();
        messages.push(msg.clone());
        match calls {
            None => {
                let text = msg["content"].as_str().unwrap_or("").to_string();
                return (text, turns, true);
            }
            Some(list) => {
                for c in list {
                    if (ctx.aborted)() {
                        return ("ABORTED".into(), turns, false);
                    }
                    let name = c["function"]["name"].as_str().unwrap_or("").to_string();
                    let raw = c["function"]["arguments"].as_str().unwrap_or("{}").to_string();
                    let args: Value = serde_json::from_str(&raw).unwrap_or_else(|_| json!({}));
                    let (ok, out) = if name == "task" {
                        match on_task {
                            Some(f) => {
                                let brief = args["brief"].as_str().unwrap_or("");
                                (true, f(brief))
                            }
                            None => (false, "task tool unavailable".into()),
                        }
                    } else {
                        exec_tool(ws, &name, &args, ctx)
                    };
                    (ctx.emit)(json!({"type":"tool","name":name,"ok":ok}));
                    messages.push(json!({"role":"tool","tool_call_id":c["id"].as_str().unwrap_or(""),"content":out}));
                }
            }
        }
    }
    (format!("hit the {}-turn cap without finishing", max_turns), turns, false)
}

fn exec_tool(ws: &Path, name: &str, a: &Value, ctx: &Ctx) -> (bool, String) {
    match name {
        "run_cmd" => {
            let cmd = a["cmd"].as_str().unwrap_or("").to_string();
            let t = a["timeout_secs"].as_u64().unwrap_or(120).min(1800);
            let on_pid = |p: Option<u32>| (ctx.pid)(p);
            let out = proc::run_cmd(ws, &cmd, Duration::from_secs(t), &on_pid);
            (out.ok, out.output)
        }
        "read_file" => {
            let p = resolve(ws, a["path"].as_str().unwrap_or(""));
            match std::fs::read(&p) {
                Ok(bytes) => {
                    let mut s = String::from_utf8_lossy(&bytes).to_string();
                    if s.len() > 32768 {
                        let mut end = 32768usize.min(s.len());
                        while end > 0 && !s.is_char_boundary(end) {
                            end -= 1;
                        }
                        s = format!("(truncated)\n{}", &s[..end]);
                    }
                    if s.is_empty() { (true, "(empty file)".into()) } else { (true, s) }
                }
                Err(e) => (false, format!("read failed: {}", e)),
            }
        }
        "write_file" => {
            let p = resolve(ws, a["path"].as_str().unwrap_or(""));
            let content = a["content"].as_str().unwrap_or("").to_string();
            if let Some(parent) = p.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            match std::fs::write(&p, &content) {
                Ok(_) => (true, format!("wrote {} bytes", content.len())),
                Err(e) => (false, format!("write failed: {}", e)),
            }
        }
        "list_dir" => {
            let p = resolve(ws, a["path"].as_str().unwrap_or("."));
            match std::fs::read_dir(&p) {
                Ok(rd) => {
                    let mut items: Vec<String> = Vec::new();
                    for e in rd.flatten() {
                        let tag = e.file_type().map(|t| if t.is_dir() { "dir " } else { "file" }).unwrap_or("?");
                        items.push(format!("{} {}", tag, e.file_name().to_string_lossy()));
                    }
                    items.sort();
                    if items.is_empty() { (true, "(empty)".into()) } else { (true, items.join("\n")) }
                }
                Err(e) => (false, format!("list failed: {}", e)),
            }
        }
        _ => (false, format!("unknown tool: {}", name)),
    }
}

fn resolve(ws: &Path, rel: &str) -> PathBuf {
    if rel.is_empty() {
        return ws.to_path_buf();
    }
    if rel.contains("..") {
        return ws.join("_blocked_");
    }
    let cand = ws.join(rel);
    let canon_ws = ws.canonicalize().unwrap_or_else(|_| ws.to_path_buf());
    match cand.canonicalize() {
        Ok(c) => {
            if c.starts_with(&canon_ws) {
                c
            } else {
                canon_ws.join("_blocked_")
            }
        }
        Err(_) => cand,
    }
}
