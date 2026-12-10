use serde_json::{json, Value};
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const ERROR_PIPE_BUSY: i32 = 231;

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Timeout(Duration),
    Server { message: String, lines: Vec<String> },
    Protocol(String),
    Spawn(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "입출력 오류: {e}"),
            Error::Timeout(d) => write!(f, "{}초 안에 답이 없음", d.as_secs()),
            Error::Server { message, .. } => write!(f, "{message}"),
            Error::Protocol(m) => write!(f, "응답 형식 오류: {m}"),
            Error::Spawn(m) => write!(f, "브리지를 띄우지 못함: {m}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone)]
pub struct Reply {
    pub lines: Vec<String>,
    pub hancom_pid: Option<u32>,
    pub ms: u64,
    pub raw: Value,
}

#[derive(Debug, Clone)]
pub struct Ping {
    pub version: String,
    pub pid: u32,
    pub hidden: bool,
    pub started: Vec<u32>,
    pub hancom_pid: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct Images {
    pub files: Vec<PathBuf>,
    pub reply: Reply,
}

#[derive(Debug, Clone)]
pub struct Pages {
    pub pages: u32,
    pub reply: Reply,
}

#[derive(Debug, Clone)]
pub struct PageText {
    pub pages: u32,
    pub text: Vec<String>,
    pub reply: Reply,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub python: String,
    pub bridge: PathBuf,
    pub idle: u64,
    pub connect_timeout: Duration,
    pub quick_timeout: Duration,
    pub work_timeout: Duration,
}

fn python_exe(cmd: &[String]) -> Option<String> {
    let mut c = Command::new(&cmd[0]);
    c.args(&cmd[1..]).args(["-c", "import win32pipe, sys; print(sys.executable)"]).stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    c.creation_flags(CREATE_NO_WINDOW);
    let o = c.output().ok().filter(|o| o.status.success())?;
    let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
    (!s.is_empty() && Path::new(&s).is_file()).then_some(s)
}

pub fn python_candidates() -> Vec<Vec<String>> {
    vec![vec!["python".into()], vec!["py".into(), "-3".into()]]
}

pub fn python_cache() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("hwpa").join("python.txt")
}

fn cached_python() -> Option<String> {
    let s = std::fs::read_to_string(python_cache()).ok()?;
    let s = s.trim().to_string();
    Path::new(&s).is_file().then_some(s)
}

pub fn find_python() -> Option<Vec<String>> {
    static FOUND: std::sync::OnceLock<Option<Vec<String>>> = std::sync::OnceLock::new();
    FOUND
        .get_or_init(|| {
            if let Ok(p) = std::env::var("HWPA_PYTHON") {
                if !p.is_empty() {
                    return Some(vec![p]);
                }
            }
            if let Some(p) = cached_python() {
                return Some(vec![p]);
            }
            let exe = python_candidates().iter().find_map(|c| python_exe(c))?;
            let cache = python_cache();
            if let Some(d) = cache.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(&cache, &exe);
            Some(vec![exe])
        })
        .clone()
}

impl Config {
    pub fn from_env() -> Config {
        let bridge = std::env::var_os("HWPA_BRIDGE").map(PathBuf::from).unwrap_or_else(find_bridge);
        Config {
            python: std::env::var("HWPA_PYTHON").unwrap_or_else(|_| "python".into()),
            bridge,
            idle: std::env::var("HWPA_IDLE").ok().and_then(|v| v.parse().ok()).unwrap_or(120),
            connect_timeout: Duration::from_secs(40),
            quick_timeout: Duration::from_secs(150),
            work_timeout: Duration::from_secs(600),
        }
    }
}

fn find_bridge() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let mut dir = exe.parent().map(Path::to_path_buf);
    while let Some(d) = dir {
        let p = d.join("hwpa_bridge.py");
        if p.is_file() {
            return p;
        }
        dir = d.parent().map(Path::to_path_buf);
    }
    PathBuf::from("hwpa_bridge.py")
}

fn fnv64(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h = (h ^ *b as u64).wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

#[cfg(windows)]
fn user_sid() -> io::Result<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, HANDLE};
    use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows_sys::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut tok: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut buf = vec![0u8; 256];
        let mut n = 0u32;
        let ok = GetTokenInformation(tok, TokenUser, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n);
        CloseHandle(tok);
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut w: *mut u16 = std::ptr::null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut w) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut len = 0;
        while *w.add(len) != 0 {
            len += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(w, len));
        LocalFree(w.cast());
        Ok(s)
    }
}

#[cfg(not(windows))]
fn user_sid() -> io::Result<String> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "한컴 브리지는 Windows에서만"))
}

pub fn pipe_name() -> io::Result<String> {
    Ok(format!(r"\\.\pipe\hwpa-{}", fnv64(&user_sid()?)))
}

pub struct Client {
    reader: Option<BufReader<File>>,
    next: u64,
    cfg: Config,
}

fn open_pipe(name: &str, wait: Duration) -> io::Result<File> {
    let t = Instant::now();
    loop {
        match OpenOptions::new().read(true).write(true).open(name) {
            Ok(f) => return Ok(f),
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && t.elapsed() < wait => {
                thread::sleep(Duration::from_millis(50))
            }
            Err(e) => return Err(e),
        }
    }
}

pub fn connect() -> Result<Client> {
    connect_with(Config::from_env())
}

pub fn connect_with(cfg: Config) -> Result<Client> {
    let f = open_pipe(&pipe_name()?, cfg.work_timeout)?;
    Ok(Client { reader: Some(BufReader::new(f)), next: 1, cfg })
}

pub fn connect_or_spawn() -> Result<Client> {
    connect_or_spawn_with(Config::from_env())
}

pub fn connect_or_spawn_with(cfg: Config) -> Result<Client> {
    match connect_with(cfg.clone()) {
        Ok(mut c) => match c.ping() {
            Ok(_) => return Ok(c),
            Err(e) => return Err(e),
        },
        Err(Error::Io(e)) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    spawn(&cfg)?;
    let t = Instant::now();
    loop {
        match connect_with(cfg.clone()) {
            Ok(mut c) => {
                c.ping()?;
                return Ok(c);
            }
            Err(Error::Io(e)) if e.kind() == io::ErrorKind::NotFound && t.elapsed() < cfg.connect_timeout => {
                thread::sleep(Duration::from_millis(50))
            }
            Err(e) => return Err(e),
        }
    }
}

fn spawn(cfg: &Config) -> Result<()> {
    let py = find_python().ok_or_else(|| Error::Spawn("pywin32가 있는 python을 찾지 못함(HWPA_PYTHON, python, py -3)".into()))?;
    let mut cmd = Command::new(&py[0]);
    cmd.args(&py[1..]).arg(&cfg.bridge)
        .args(["--spawn", "--idle", &cfg.idle.to_string()])
        .env("PYTHONIOENCODING", "utf-8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().map_err(|e| Error::Spawn(format!("{} {}: {e}", cfg.python, cfg.bridge.display())))?;
    if !out.status.success() {
        return Err(Error::Spawn(format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout).trim(),
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(())
}

fn path_str(p: &Path) -> Result<String> {
    let abs = std::path::absolute(p)?;
    abs.to_str().map(str::to_owned).ok_or_else(|| Error::Protocol(format!("경로가 UTF-8이 아님: {}", p.display())))
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default()
}

fn reply(v: Value) -> Reply {
    Reply {
        lines: strings(&v["lines"]),
        hancom_pid: v["hancom_pid"].as_u64().map(|x| x as u32),
        ms: v["ms"].as_u64().unwrap_or(0),
        raw: v,
    }
}

impl Client {
    pub fn call(&mut self, mut req: Value, timeout: Duration) -> Result<Value> {
        let mut reader = self.reader.take().ok_or_else(|| Error::Protocol("앞 요청이 시간 초과로 끊긴 연결".into()))?;
        let id = self.next;
        self.next += 1;
        req["id"] = json!(id);
        let mut line = serde_json::to_vec(&req).map_err(|e| Error::Protocol(e.to_string()))?;
        line.push(b'\n');
        reader.get_mut().write_all(&line)?;
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut s = String::new();
            let r = reader.read_line(&mut s).map(|_| s);
            let _ = tx.send((reader, r));
        });
        let (reader, got) = rx.recv_timeout(timeout).map_err(|_| Error::Timeout(timeout))?;
        self.reader = Some(reader);
        let s = got?;
        if s.is_empty() {
            return Err(Error::Protocol("서버가 연결을 닫음".into()));
        }
        let v: Value = serde_json::from_str(&s).map_err(|e| Error::Protocol(e.to_string()))?;
        if v["id"].as_u64() != Some(id) {
            return Err(Error::Protocol(format!("id가 다름: {} 보냄, {} 받음", id, v["id"])));
        }
        if v["ok"].as_bool() != Some(true) {
            return Err(Error::Server {
                message: v["error"].as_str().unwrap_or("알 수 없는 오류").to_owned(),
                lines: strings(&v["lines"]),
            });
        }
        Ok(v)
    }

    pub fn ping(&mut self) -> Result<Ping> {
        let v = self.call(json!({"op": "ping"}), self.cfg.connect_timeout)?;
        Ok(Ping {
            version: v["version"].as_str().unwrap_or("").to_owned(),
            pid: v["pid"].as_u64().unwrap_or(0) as u32,
            hidden: v["hidden"].as_bool().unwrap_or(false),
            started: v["started"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|p| p as u32)).collect()).unwrap_or_default(),
            hancom_pid: v["hancom_pid"].as_u64().map(|x| x as u32),
        })
    }

    pub fn version(&mut self) -> Result<String> {
        Ok(self.ping()?.version)
    }

    pub fn layout(&mut self, src: &Path, dst: &Path) -> Result<Reply> {
        let t = self.cfg.work_timeout;
        Ok(reply(self.call(json!({"op": "layout", "src": path_str(src)?, "dst": path_str(dst)?}), t)?))
    }

    pub fn page_images(&mut self, src: &Path, dir: &Path, dpi: u32, pages: Option<&[u32]>) -> Result<Images> {
        let mut req = json!({"op": "page_images", "src": path_str(src)?, "dst": path_str(dir)?, "dpi": dpi});
        if let Some(p) = pages {
            req["pages"] = json!(p);
        }
        let t = self.cfg.work_timeout;
        let v = self.call(req, t)?;
        Ok(Images { files: strings(&v["files"]).into_iter().map(PathBuf::from).collect(), reply: reply(v) })
    }

    pub fn page_count(&mut self, src: &Path) -> Result<Pages> {
        let t = self.cfg.quick_timeout;
        let v = self.call(json!({"op": "page_count", "src": path_str(src)?}), t)?;
        Ok(Pages { pages: v["pages"].as_u64().unwrap_or(0) as u32, reply: reply(v) })
    }

    pub fn pdf(&mut self, src: &Path, dst: &Path) -> Result<Pages> {
        let t = self.cfg.work_timeout;
        let v = self.call(json!({"op": "pdf", "src": path_str(src)?, "dst": path_str(dst)?}), t)?;
        Ok(Pages { pages: v["pages"].as_u64().unwrap_or(0) as u32, reply: reply(v) })
    }

    pub fn ops(&mut self, src: Option<&Path>, dst: &Path, ops: &Value, keep_going: bool) -> Result<Reply> {
        let src = match src {
            Some(p) => json!(path_str(p)?),
            None => json!("new"),
        };
        let t = self.cfg.work_timeout;
        Ok(reply(self.call(json!({"op": "ops", "src": src, "dst": path_str(dst)?, "ops": ops, "keep_going": keep_going}), t)?))
    }

    pub fn page_text(&mut self, src: &Path, page: Option<u32>) -> Result<PageText> {
        let mut req = json!({"op": "page_text", "src": path_str(src)?});
        if let Some(n) = page {
            req["page"] = json!(n);
        }
        let t = self.cfg.quick_timeout;
        let v = self.call(req, t)?;
        let text = match &v["text"] {
            Value::String(s) => vec![s.clone()],
            other => strings(other),
        };
        Ok(PageText { pages: v["pages"].as_u64().unwrap_or(0) as u32, text, reply: reply(v) })
    }

    pub fn convert(&mut self, src: &Path, dst: &Path, single_file: bool, plus: bool) -> Result<Reply> {
        let t = self.cfg.work_timeout;
        Ok(reply(self.call(
            json!({"op": "convert", "src": path_str(src)?, "dst": path_str(dst)?, "single_file": single_file, "plus": plus}),
            t,
        )?))
    }

    pub fn shutdown(mut self) -> Result<()> {
        let t = self.cfg.quick_timeout;
        self.call(json!({"op": "shutdown"}), t).map(|_| ())
    }
}
