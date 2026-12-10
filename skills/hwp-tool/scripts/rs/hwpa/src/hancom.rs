use hwpa_hancom::Client;
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

pub struct Hancom {
    c: Option<Client>,
    pub failed: Option<String>,
}

const WORK: Duration = Duration::from_secs(600);

impl Hancom {
    pub fn start() -> Hancom {
        if !crate::jobs::hancom_installed() {
            return Hancom { c: None, failed: Some("한컴 없음".into()) };
        }
        match hwpa_hancom::connect_or_spawn() {
            Ok(c) => Hancom { c: Some(c), failed: None },
            Err(e) => Hancom { c: None, failed: Some(e.to_string()) },
        }
    }

    pub fn off() -> Hancom {
        Hancom { c: None, failed: None }
    }

    pub fn on(&self) -> bool {
        self.c.is_some()
    }

    pub fn call(&mut self, req: Value) -> Result<Value, String> {
        let c = self.c.as_mut().ok_or("한컴 다리 없음")?;
        c.call(req, WORK).map_err(|e| match e {
            hwpa_hancom::Error::Server { message, lines } => {
                let mut s = String::new();
                for l in lines {
                    s.push_str(&l);
                    s.push('\n');
                }
                format!("{s}\u{0}{message}")
            }
            other => other.to_string(),
        })
    }
}

pub fn abs(p: &str) -> String {
    std::path::absolute(Path::new(p)).map(|x| x.to_string_lossy().into_owned()).unwrap_or_else(|_| p.to_string())
}

pub fn lines(v: &Value) -> Vec<String> {
    v["lines"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

pub fn req(op: &str, src: &str, dst: Option<&str>) -> Value {
    let mut r = json!({"op": op, "src": abs(src)});
    if let Some(d) = dst {
        r["dst"] = json!(abs(d));
    }
    r
}

pub enum CliFail {
    NoBridge,
    Broke(String),
}

pub fn cli(argv: &[String]) -> Result<hwpa_out::Outcome, CliFail> {
    let mut h = Hancom::start();
    if let Some(f) = h.failed.take() {
        let _ = f;
        return Err(CliFail::NoBridge);
    }
    let cwd = std::env::current_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let mut v = match h.c.as_mut().map(|c| c.call(json!({"op": "cli", "argv": argv, "cwd": cwd}), WORK)) {
        Some(Ok(v)) => v,
        Some(Err(hwpa_hancom::Error::Server { message, .. })) => return Err(CliFail::Broke(message)),
        Some(Err(e)) => return Err(CliFail::Broke(e.to_string())),
        None => return Err(CliFail::NoBridge),
    };
    Ok(hwpa_out::Outcome {
        out: v["out"].take().as_str().unwrap_or("").as_bytes().to_vec(),
        err: v["err"].as_str().unwrap_or("").to_string(),
        code: v["code"].as_i64().unwrap_or(1) as i32,
    })
}

pub fn bridgeable(argv: &[String]) -> bool {
    let cmds = ["edit", "write", "convert", "render", "info", "compare", "check", "typeset", "form-fill", "fields", "replace", "fill"];
    argv.first().is_some_and(|c| cmds.contains(&c.as_str()))
        && !argv.iter().any(|a| a == "-h" || a == "--help")
        && std::env::var("HWP_TIMING").map(|v| v != "1").unwrap_or(true)
        && crate::jobs::hancom_installed()
}
