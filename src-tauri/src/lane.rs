use serde_json::{json, Value};
use std::time::Duration;

pub struct Lane {
    pub base: String,
    pub key: String,
    pub model: String,
}

pub struct Ctx {
    pub emit: Box<dyn Fn(Value) + Send + Sync>,
    pub pid: Box<dyn Fn(Option<u32>) + Send + Sync>,
    pub aborted: Box<dyn Fn() -> bool + Send + Sync>,
    pub tokens: Box<dyn Fn(u64, u64) + Send + Sync>,
}

impl Lane {
    pub fn chat(&self, messages: &[Value], tools: &Value, ctx: &Ctx) -> Result<Value, String> {
        let url = format!("{}/chat/completions", self.base);
        let body = json!({ "model": self.model, "messages": messages, "tools": tools });
        let mut delay = 2u64;
        for attempt in 0..12 {
            if (ctx.aborted)() {
                return Err("aborted".into());
            }
            match ureq::post(&url)
                .set("Authorization", &format!("Bearer {}", self.key))
                .timeout(Duration::from_secs(300))
                .send_json(&body)
            {
                Ok(res) => {
                    let v: Value = res.into_json().map_err(|e| e.to_string())?;
                    if v.get("error").is_some() {
                        return Err(format!("api error: {}", v["error"]));
                    }
                    let pi = v["usage"]["prompt_tokens"].as_u64().unwrap_or(0);
                    let co = v["usage"]["completion_tokens"].as_u64().unwrap_or(0);
                    if pi > 0 || co > 0 {
                        (ctx.tokens)(pi, co);
                    }
                    let msg = v["choices"][0]["message"].clone();
                    if msg.is_null() {
                        return Err("unexpected response shape".into());
                    }
                    return Ok(msg);
                }
                Err(ureq::Error::Status(code, _)) if code == 429 || code >= 500 => {
                    (ctx.emit)(json!({"type":"lane-retry","status":code,"attempt":attempt+1,"delay":delay}));
                    std::thread::sleep(Duration::from_secs(delay));
                    delay = (delay * 2).min(30);
                }
                Err(ureq::Error::Transport(t)) => {
                    (ctx.emit)(json!({"type":"lane-retry","status":"transport","attempt":attempt+1,"delay":delay,"detail":t.to_string()}));
                    std::thread::sleep(Duration::from_secs(delay));
                    delay = (delay * 2).min(30);
                }
                Err(e) => return Err(format!("lane error: {}", e)),
            }
        }
        Err("lane: too many retries".into())
    }
}
