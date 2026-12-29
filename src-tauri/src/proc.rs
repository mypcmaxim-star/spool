use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct CmdOut {
    pub ok: bool,
    pub code: i32,
    pub output: String,
    pub timed_out: bool,
}

pub fn run_cmd(dir: &Path, cmd: &str, timeout: Duration, on_pid: &dyn Fn(Option<u32>)) -> CmdOut {
    let spawned = Command::new("cmd")
        .args(["/C", cmd])
        .current_dir(dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    let mut child = match spawned {
        Ok(c) => c,
        Err(e) => {
            return CmdOut { ok: false, code: -1, output: format!("spawn failed: {}", e), timed_out: false }
        }
    };
    on_pid(Some(child.id()));
    let so = drain(child.stdout.take().unwrap());
    let se = drain(child.stderr.take().unwrap());
    let start = Instant::now();
    let mut timed_out = false;
    let mut code = -1i32;
    let mut ok = false;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                ok = status.success();
                code = status.code().unwrap_or(-1);
                break;
            }
            Ok(None) => {
                if start.elapsed() > timeout {
                    timed_out = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            Err(_) => break,
        }
    }
    if timed_out {
        let _ = Command::new("taskkill")
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        let _ = child.wait();
    }
    let out_s = so.join().unwrap_or_default();
    let err_s = se.join().unwrap_or_default();
    on_pid(None);
    let mut output = cap(&format!("{}{}", out_s, err_s));
    if timed_out {
        output = format!("TIMED OUT after {}s\n{}", timeout.as_secs(), output);
    }
    CmdOut { ok, code, output, timed_out }
}

fn drain(r: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut r = r;
        let mut buf = [0u8; 8192];
        let mut acc: Vec<u8> = Vec::new();
        loop {
            match r.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => acc.extend_from_slice(&buf[..n]),
                Err(_) => break,
            }
        }
        String::from_utf8_lossy(&acc).to_string()
    })
}

fn cap(s: &str) -> String {
    let max = 8192usize;
    if s.len() <= max {
        return s.to_string();
    }
    let lines: Vec<&str> = s.lines().collect();
    let mut keep: Vec<&str> = Vec::new();
    let mut len = 0usize;
    for l in lines.iter().rev() {
        len += l.len() + 1;
        if len > max {
            break;
        }
        keep.push(l);
    }
    keep.reverse();
    format!("(output truncated, last {} lines)\n{}", keep.len(), keep.join("\n"))
}
