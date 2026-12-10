use crate::opts::{flag, many, parse, pick, val, Kind, Opts, Spec};
use hwpa_out::Outcome;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub enum Job {
    Read { file: String, format: String, output: Option<String> },
    Convert { file: String, output: String, to_hwp: bool },
    Edit(Edit),
    Write(crate::write::Args),
    FormMap { file: String, output: Option<String> },
    FormFill { file: String, data: String, edit: Option<Edit> },
    Diff { file: String, other: String, json: bool, output: Option<String> },
    Actions { query: Option<String>, items: bool },
    Info { file: String },
    ReadExtra { flag: &'static str, file: String },
    ToMarkdown { file: String, output: String },
}

pub struct Edit {
    src: Option<String>,
    output: String,
    ops: Option<Vec<Value>>,
    tail: Tail,
}

#[derive(Default)]
pub struct Tail {
    com: bool,
    keep: bool,
    relayout: bool,
    check_dir: Option<String>,
    qa: bool,
}

impl Tail {
    fn hancom(&self) -> bool {
        self.com || self.relayout || self.check_dir.is_some() || self.qa
    }
}

type Plan = Result<Job, String>;

fn is_ole(path: &str) -> bool {
    use std::io::Read;
    let mut h = [0u8; 4];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut h)).is_ok() && h == [0xd0, 0xcf, 0x11, 0xe0]
}

fn is_zip(path: &str) -> bool {
    use std::io::Read;
    let mut h = [0u8; 4];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut h)).is_ok() && &h == b"PK\x03\x04"
}

fn same_file(a: &str, b: &str) -> bool {
    let abs = |p: &str| std::path::absolute(p).map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
    abs(a) == abs(b)
}

#[cfg(windows)]
pub fn hancom_installed() -> bool {
    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(key: isize, sub: *const u16, opt: u32, sam: u32, out: *mut isize) -> i32;
        fn RegCloseKey(key: isize) -> i32;
    }
    let name: Vec<u16> = "HWPFrame.HwpObject".encode_utf16().chain(Some(0)).collect();
    let mut k: isize = 0;
    let r = unsafe { RegOpenKeyExW(0x8000_0000u32 as i32 as isize, name.as_ptr(), 0, 0x20019, &mut k) };
    if r == 0 {
        unsafe { RegCloseKey(k) };
    }
    r == 0
}

#[cfg(not(windows))]
pub fn hancom_installed() -> bool {
    false
}

fn ext(p: &str) -> String {
    Path::new(p).extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default()
}

const READ: &[Spec] = &[
    pick(&["--format"], "format", &["md", "text", "json", "chunks"]),
    pick(&["--engine"], "engine", &["auto", "direct", "kordoc", "com"]),
    val(&["-o", "--output"], "output"),
];
const CONVERT: &[Spec] = &[
    val(&["-o", "--output"], "output"),
    pick(&["--engine"], "engine", &["auto", "com", "direct"]),
    flag(&["--single-file"], "single"),
    flag(&["--plus"], "plus"),
];
const EDIT: &[Spec] = &[
    val(&["-o", "--output"], "output"),
    val(&["--ops"], "ops"),
    many(&["--op"], "op"),
    pick(&["--engine"], "engine", &["auto", "com", "direct"]),
    flag(&["--keep-going"], "keep"),
    val(&["--check"], "check"),
    flag(&["--no-check"], "no_check"),
    pick(&["--layout"], "layout", &["auto", "hancom", "none"]),
    flag(&["--timing"], "timing"),
];
const WRITE: &[Spec] = &[
    val(&["-o", "--output"], "output"),
    pick(&["--engine"], "engine", &["auto", "com", "direct"]),
    pick(&["--style"], "style", &["report", "paper"]),
    val(&["--header"], "header"),
    val(&["--theme"], "theme"),
    flag(&["--cover"], "cover"),
    Spec { names: &["--toc"], key: "toc", kind: Kind::Maybe("1", &["0", "1", "2"]) },
    flag(&["--polish"], "polish"),
    flag(&["--no-polish"], "no_polish"),
    flag(&["--no-check"], "no_check"),
    val(&["--check"], "check"),
    flag(&["--timing"], "timing"),
];
const FORM_MAP: &[Spec] = &[val(&["-o", "--output"], "output"), pick(&["--engine"], "engine", &["direct", "auto"])];
const FORM_FILL: &[Spec] = &[
    val(&["--data"], "data"),
    val(&["-o", "--output"], "output"),
    pick(&["--engine"], "engine", &["auto", "com", "direct"]),
    flag(&["--dry-run"], "dry"),
    flag(&["--keep-going"], "keep"),
    val(&["--check"], "check"),
    flag(&["--no-check"], "no_check"),
    pick(&["--layout"], "layout", &["auto", "hancom", "none"]),
];
const DIFF: &[Spec] = &[flag(&["--json"], "json"), val(&["-o", "--output"], "output")];
const ACTIONS: &[Spec] = &[flag(&["--items"], "items")];
const INFO: &[Spec] = &[flag(&["--pages"], "pages")];

fn need(o: &Opts, key: &str) -> Result<String, String> {
    o.get(key).map(String::from).ok_or_else(|| format!("{key} 없음"))
}

fn timing_env() -> bool {
    std::env::var("HWP_TIMING").map(|v| v == "1").unwrap_or(false)
}

pub fn plan(argv: &[String], _here: &Path) -> Plan {
    let (cmd, rest) = argv.split_first().ok_or("명령 없음")?;
    if timing_env() {
        return Err("HWP_TIMING".into());
    }
    match cmd.as_str() {
        "read" => plan_read(rest),
        "convert" => plan_convert(rest),
        "edit" => plan_edit(rest),
        "write" => plan_write(rest),
        "form-map" => {
            let o = parse(rest, FORM_MAP, 1)?;
            Ok(Job::FormMap { file: o.pos[0].clone(), output: o.get("output").map(String::from) })
        }
        "form-fill" => plan_form_fill(rest),
        "diff" => {
            let o = parse(rest, DIFF, 2)?;
            Ok(Job::Diff { file: o.pos[0].clone(), other: o.pos[1].clone(), json: o.on("json"), output: o.get("output").map(String::from) })
        }
        "actions" => {
            let o = parse(rest, ACTIONS, usize::from(rest.iter().any(|a| !a.starts_with('-'))))?;
            Ok(Job::Actions { query: o.pos.first().cloned(), items: o.on("items") })
        }
        "info" => {
            let o = parse(rest, INFO, 1)?;
            let file = o.pos[0].clone();
            if o.on("pages") && hancom_installed() {
                return Err("info: 쪽수는 한컴".into());
            }
            if !is_ole(&file) && !is_zip(&file) {
                return Err("info: HWP·HWPX가 아님".into());
            }
            Ok(Job::Info { file })
        }
        "outline" | "fields" => {
            let o = parse(rest, &[], 1)?;
            let file = o.pos[0].clone();
            let flag = if cmd == "outline" { "--outline" } else { "--fields" };
            if cmd == "fields" && (hancom_installed() || !is_zip(&file)) {
                return Err("fields: 한컴 경로".into());
            }
            if !is_ole(&file) && !is_zip(&file) {
                return Err("outline: HWP·HWPX가 아님".into());
            }
            Ok(Job::ReadExtra { flag, file })
        }
        other => Err(format!("{other}: 아직 python")),
    }
}

fn plan_read(rest: &[String]) -> Plan {
    let o = parse(rest, READ, 1)?;
    let format = o.get("format").unwrap_or("md").to_string();
    let engine = o.get("engine").unwrap_or("auto");
    let file = o.pos[0].clone();
    if !matches!(format.as_str(), "md" | "text" | "json") || !matches!(engine, "auto" | "direct") || file.starts_with('-') {
        return Err("read: 형식·엔진".into());
    }
    if !is_ole(&file) && !is_zip(&file) {
        return Err("read: HWP·HWPX가 아님".into());
    }
    Ok(Job::Read { file, format, output: o.get("output").map(String::from) })
}

fn direct(engine: &str) -> bool {
    engine == "direct" || (engine == "auto" && !hancom_installed())
}

fn plan_convert(rest: &[String]) -> Plan {
    let o = parse(rest, CONVERT, 1)?;
    let file = o.pos[0].clone();
    let output = need(&o, "output")?;
    if same_file(&file, &output) {
        return Err("convert: 같은 파일".into());
    }
    if ext(&output) == ".md" {
        if !is_ole(&file) && !is_zip(&file) {
            return Err("convert: HWP·HWPX가 아님".into());
        }
        return Ok(Job::ToMarkdown { file, output });
    }
    if !direct(o.get("engine").unwrap_or("auto")) {
        return Err("convert: 한컴 경로".into());
    }
    match (ext(&output).as_str(), is_ole(&file)) {
        (".hwp", false) => Ok(Job::Convert { file, output, to_hwp: true }),
        (".hwpx", true) => Ok(Job::Convert { file, output, to_hwp: false }),
        _ => Err("convert: 이 방향은 아직 python".into()),
    }
}

const COM_ONLY: &[&str] = &["action", "memo", "bookmark", "bookmark.list", "ruby", "toc", "caption", "track_changes"];

fn op_name(o: &Value) -> &str {
    o.get("op").and_then(Value::as_str).unwrap_or("")
}

fn only_replace_fill(ops: &[Value]) -> bool {
    ops.iter().all(|o| matches!(op_name(o), "replace" | "fill") && !truthy(o.get("scope")))
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Object(m)) => !m.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::Bool(true)) => true,
    }
}

fn engine_of(engine: &str, src: Option<&str>, output: &str, ops: &[Value]) -> String {
    if engine != "auto" {
        return engine.into();
    }
    if !hancom_installed() {
        return "direct".into();
    }
    let src_hwp = src.map(is_ole).unwrap_or(false);
    let out_hwp = output.to_lowercase().ends_with(".hwp");
    if ops.iter().any(|o| COM_ONLY.contains(&op_name(o))) {
        return "com".into();
    }
    if ops.iter().any(|o| op_name(o) == "image" && (truthy(o.get("over")) || truthy(o.get("float")))) {
        return "direct".into();
    }
    if !src_hwp && !out_hwp {
        return "direct".into();
    }
    if src_hwp && out_hwp && only_replace_fill(ops) {
        return "direct".into();
    }
    "com".into()
}

fn layout_none(layout: &str) -> bool {
    layout == "none" || (layout == "auto" && !hancom_installed())
}

fn load_ops(o: &Opts) -> Result<Vec<Value>, String> {
    let mut ops = vec![];
    if let Some(p) = o.get("ops") {
        let raw = std::fs::read(p).map_err(|e| format!("ops: {e}"))?;
        if raw.starts_with(b"\xEF\xBB\xBF") {
            return Err("ops: BOM".into());
        }
        match serde_json::from_slice::<Value>(&raw).map_err(|e| format!("ops: {e}"))? {
            Value::Array(a) => ops.extend(a),
            Value::Object(m) => match m.get("ops") {
                Some(Value::Array(a)) => ops.extend(a.iter().cloned()),
                None => {}
                _ => return Err("ops: 모양".into()),
            },
            _ => return Err("ops: 모양".into()),
        }
    }
    for s in o.all("op") {
        ops.push(serde_json::from_str(s).map_err(|e| format!("op: {e}"))?);
    }
    if ops.is_empty() {
        return Err("ops 없음".into());
    }
    if ops.iter().any(|x| !x.is_object() || x.get("op").and_then(Value::as_str).is_none()) {
        return Err("ops: op 이름".into());
    }
    Ok(ops)
}

fn plan_edit(rest: &[String]) -> Plan {
    let o = parse(rest, EDIT, 1)?;
    let output = need(&o, "output")?;
    let new = o.pos[0].to_lowercase() == "new";
    let src = (!new).then(|| o.pos[0].clone());
    if let Some(s) = &src {
        if same_file(s, &output) {
            return Err("edit: 같은 파일".into());
        }
    }
    let ops = load_ops(&o)?;
    if o.on("timing") {
        return Err("edit: 시간 선택".into());
    }
    let low = output.to_lowercase();
    let doc_out = low.ends_with(".hwp") || low.ends_with(".hwpx");
    let com = engine_of(o.get("engine").unwrap_or("auto"), src.as_deref(), &output, &ops) == "com";
    if !com {
        if o.on("keep") {
            return Err("edit: --keep-going 직접 경로".into());
        }
        if !doc_out {
            return Err("edit: 출력 형식".into());
        }
        if low.ends_with(".hwp") && src.as_deref().map(is_ole).unwrap_or(false) && only_replace_fill(&ops) {
            return Err("edit: HWP 직접 쓰기는 아직 python".into());
        }
    }
    if (com || o.get("check").is_some()) && !hancom_installed() {
        return Err("edit: 한컴 없음".into());
    }
    let tail = Tail {
        com,
        keep: o.on("keep"),
        relayout: !com && doc_out && !layout_none(o.get("layout").unwrap_or("auto")),
        check_dir: o.get("check").map(String::from),
        qa: !o.on("no_check") && doc_out,
    };
    Ok(Job::Edit(Edit { src, output, ops: Some(ops), tail }))
}

fn plan_write(rest: &[String]) -> Plan {
    let o = parse(rest, WRITE, 1)?;
    let file = o.pos[0].clone();
    let output = need(&o, "output")?;
    if !matches!(ext(&file).as_str(), ".md" | ".markdown" | ".txt") || o.get("engine") == Some("com") {
        return Err("write: 한컴 경로".into());
    }
    let polish = hancom_installed() && !o.on("no_polish");
    let check = !o.on("no_check");
    let low = output.to_lowercase();
    if !low.ends_with(".hwpx") && !low.ends_with(".hwp") {
        return Err("write: 출력 형식".into());
    }
    let cli = md2ops::report::Cli {
        theme: o.get("theme").map(String::from),
        cover: o.on("cover").then(|| "yes".to_string()),
        toc: o.get("toc").map(String::from),
    };
    Ok(Job::Write(crate::write::Args {
        file,
        output,
        style: o.get("style").unwrap_or("report").into(),
        header: o.get("header").map(String::from),
        cli,
        polish,
        check,
        check_dir: o.get("check").map(String::from),
        timing: o.on("timing"),
    }))
}

fn plan_form_fill(rest: &[String]) -> Plan {
    let o = parse(rest, FORM_FILL, 1)?;
    let file = o.pos[0].clone();
    let output = need(&o, "output")?;
    let data = need(&o, "data")?;
    if same_file(&file, &output) {
        return Err("form-fill: 같은 파일".into());
    }
    if o.on("dry") {
        return Ok(Job::FormFill { file, data, edit: None });
    }
    if o.on("keep") || o.on("check") || !o.on("no_check") {
        return Err("form-fill: 검수·계속 선택".into());
    }
    let engine = o.get("engine").unwrap_or("direct");
    let layout = o.get("layout").unwrap_or("none");
    if engine == "com" || !layout_none(layout) {
        return Err("form-fill: 한컴 경로".into());
    }
    if engine == "auto" && hancom_installed() {
        return Err("form-fill: 엔진 auto는 ops를 본 뒤 정함".into());
    }
    let out_hwp = output.to_lowercase().ends_with(".hwp");
    if !out_hwp && !output.to_lowercase().ends_with(".hwpx") {
        return Err("form-fill: 출력 형식".into());
    }
    Ok(Job::FormFill { file: file.clone(), data, edit: Some(Edit { src: Some(file), output, ops: None, tail: Tail::default() }) })
}

pub fn run(job: Job, here: &Path) -> Result<Outcome, String> {
    match job {
        Job::ReadExtra { flag, file } => {
            let o = hwp_read::cli(&[flag.to_string(), file]);
            if o.code != 0 {
                return Err(format!("hwp-read {flag} 실패"));
            }
            Ok(o)
        }
        Job::Read { file, format, output } => {
            let mut a = vec![file, "--format".into(), format];
            if let Some(o) = output {
                a.extend(["-o".into(), o]);
            }
            let o = hwp_read::cli(&a);
            if o.code != 0 {
                return Err("hwp-read 실패".into());
            }
            Ok(o)
        }
        Job::Convert { file, output, to_hwp } => {
            let mut o = Outcome::default();
            if to_hwp {
                for w in hwpx2hwp::convert(&file, &output)? {
                    o.say(&format!("변환 경고: {w}"));
                }
                o.say(&format!("직접 경로(hwpx2hwp) · 저장: {output}"));
            } else {
                for w in hwp2hwpx::convert(&file, &output)? {
                    o.say(&format!("변환 경고: {w}"));
                }
                o.say(&format!("직접 경로(우리 변환기 hwp2hwpx(Rust)) · 저장: {output}"));
            }
            Ok(o)
        }
        Job::Edit(e) => {
            let mut o = Outcome::default();
            run_edit(&e, e.ops.as_deref().unwrap_or(&[]), here, &mut o)?;
            Ok(o)
        }
        Job::Write(a) => crate::write::run(&a, here),
        Job::FormMap { file, output } => {
            let k = hwp_kit::cli(&["form-map".into(), file]);
            if k.code != 0 {
                return Err("hwp-kit form-map 실패".into());
            }
            let mut o = Outcome::default();
            let text = String::from_utf8(k.out).map_err(|e| e.to_string())?;
            let body = text.strip_suffix('\n').unwrap_or(&text);
            if let Some(p) = output {
                std::fs::write(&p, crlf(body)).map_err(|e| e.to_string())?;
                o.say(&format!("저장: {p}"));
            }
            o.out = text.into_bytes();
            Ok(o)
        }
        Job::FormFill { file, data, edit } => {
            let k = hwp_kit::cli(&["form-ops".into(), file, "--data".into(), data]);
            match (k.code, edit) {
                (2, _) => Err("hwp-kit form-ops 미지원".into()),
                (0, None) | (1, _) => Ok(k),
                (0, Some(e)) => {
                    let ops: Vec<Value> = serde_json::from_slice(&k.out).map_err(|e| e.to_string())?;
                    let mut o = Outcome { err: k.err, ..Default::default() };
                    if e.output.to_lowercase().ends_with(".hwp") && e.src.as_deref().map(is_ole).unwrap_or(false) && only_replace_fill(&ops) {
                        return Err("form-fill: HWP 직접 쓰기는 아직 python".into());
                    }
                    run_edit(&e, &ops, here, &mut o)?;
                    Ok(o)
                }
                _ => Err("hwp-kit form-ops".into()),
            }
        }
        Job::Diff { file, other, json, output } => {
            let mut a = vec!["diff".to_string(), file, other];
            if json {
                a.push("--json".into());
            }
            let k = hwp_kit::cli(&a);
            if k.code != 0 {
                return Err("hwp-kit diff 실패".into());
            }
            match output {
                None => Ok(k),
                Some(p) => emit_file(&p, &k.out),
            }
        }
        Job::Info { file } => info(&file),
        Job::ToMarkdown { file, output } => {
            let r = hwp_read::read(&file, "md").map_err(|e| e.0)?;
            emit_file(&output, r.text.as_bytes())
        }
        Job::Actions { query, items } => crate::actions::run(&here.join("data").join("actions.json"), query.as_deref(), items),
    }
}

fn crlf(s: &str) -> Vec<u8> {
    hwp_read::text_mode(s)
}

fn emit_file(path: &str, text: &[u8]) -> Result<Outcome, String> {
    let s = std::str::from_utf8(text).map_err(|e| e.to_string())?;
    let abs = std::path::absolute(path).map_err(|e| e.to_string())?;
    if let Some(d) = abs.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, crlf(s)).map_err(|e| e.to_string())?;
    let mut o = Outcome::default();
    o.say(&format!("저장: {path}"));
    Ok(o)
}

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Result<TempDir, String> {
        let base = std::env::temp_dir();
        for n in 0..1000u32 {
            let p = base.join(format!("hwpa_{}_{}", std::process::id(), n));
            if std::fs::create_dir(&p).is_ok() {
                return Ok(TempDir(p));
            }
        }
        Err("임시 폴더".into())
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn hwpx_edit(src: Option<&str>, target: &str, ops: &[Value], here: &Path, o: &mut Outcome) -> Result<(), String> {
    let tmp;
    let mut src = src.map(String::from);
    if let Some(s) = src.clone().filter(|s| is_ole(s)) {
        tmp = TempDir::new()?;
        let conv = tmp.0.join("in.hwpx").to_string_lossy().into_owned();
        let warns = hwp2hwpx::convert(&s, &conv)?;
        o.say("HWP → HWPX 변환(한컴 없이, 우리 변환기 hwp2hwpx(Rust)) 뒤 고칩니다");
        for w in warns {
            o.say(&format!("변환 경고: {w}"));
        }
        src = Some(conv);
    }
    let blank = here.join("data").join("blank.hwpx").to_string_lossy().into_owned();
    for line in hwpx_ops::apply(src.as_deref(), target, ops, Some(&blank))? {
        o.say(&line);
    }
    Ok(())
}

fn to_hwp_last(target: &str, output: &str, o: &mut Outcome) -> Result<(), String> {
    let warns = hwpx2hwp::convert(target, output);
    let _ = std::fs::remove_file(target);
    for w in warns? {
        o.say(&format!("변환 경고: {w}"));
    }
    Ok(())
}

fn run_edit(e: &Edit, ops: &[Value], here: &Path, o: &mut Outcome) -> Result<(), String> {
    let t = &e.tail;
    let want = t.hancom() && hancom_installed();
    let mut h = if want { crate::hancom::Hancom::start() } else { crate::hancom::Hancom::off() };
    if want && !h.on() {
        return Err(format!("한컴 다리: {}", h.failed.clone().unwrap_or_default()));
    }
    let start = Instant::now();
    if t.com {
        let r = serde_json::json!({"op": "ops", "src": e.src.as_deref().map(crate::hancom::abs).unwrap_or_else(|| "new".into()),
            "dst": crate::hancom::abs(&e.output), "ops": ops, "keep_going": t.keep});
        match h.call(r) {
            Ok(v) => crate::hancom::lines(&v).iter().for_each(|l| o.say(l)),
            Err(m) => {
                let (lines, msg) = m.split_once('\u{0}').unwrap_or(("", m.as_str()));
                o.err.push_str(lines);
                o.say(msg);
                o.code = 1;
                return Ok(());
            }
        }
    } else {
        let to_hwp = e.output.to_lowercase().ends_with(".hwp");
        let target = if to_hwp { format!("{}.tmp.hwpx", e.output) } else { e.output.clone() };
        hwpx_edit(e.src.as_deref(), &target, ops, here, o)?;
        if to_hwp {
            to_hwp_last(&target, &e.output, o)?;
        }
        o.say(&format!("직접 경로 · {:.1}초 · 저장: {}", start.elapsed().as_secs_f64(), e.output));
        if t.relayout {
            let mut r = crate::hancom::req("relayout_in_place", &e.output, None);
            r["seed"] = serde_json::json!(t.qa);
            h.call(r).map_err(|m| m.replace('\u{0}', ""))?;
            o.say("줄 배치: 한컴으로 다시 짜서 써 둠(--layout none이면 생략)");
        } else {
            o.say("줄 배치: 없음 — 한컴 데스크톱은 열 때 다시 짠다. 한컴 뷰어·웹 한글·모바일은 확인 안 됨");
        }
    }
    if let Some(dir) = &t.check_dir {
        let mut r = crate::hancom::req("check_report", e.src.as_deref().unwrap_or("x"), Some(&e.output));
        if e.src.is_none() {
            r.as_object_mut().map(|m| m.remove("src"));
        }
        r["folder"] = serde_json::json!(crate::hancom::abs(dir));
        let v = h.call(r).map_err(|m| m.replace('\u{0}', ""))?;
        let out = v["out"].as_str().unwrap_or("").replace("\r\n", "\n").replace('\n', "\r\n");
        o.out.extend_from_slice(out.as_bytes());
    }
    if t.qa {
        let folder = t.check_dir.as_ref().map(|c| crate::qa::join(c, "검수"));
        let rep = crate::qa::inspect(&mut h, &e.output, None, folder.as_deref(), e.src.is_none(), true)?;
        for l in crate::qa::summary(&rep) {
            o.say(&l);
        }
        if crate::qa::has_error(&rep) {
            o.say(&format!("검수에 걸렸습니다 — 위 오류를 고치고 쪽 그림을 확인한 뒤 넘기세요(파일은 저장됨: {}). 검수를 건너뛰려면 --no-check", e.output));
            o.code = 3;
        }
    }
    Ok(())
}

fn info(file: &str) -> Result<Outcome, String> {
    use hwp_read::model::{Block, Info, Item};
    let size = std::fs::metadata(file).map_err(|e| e.to_string())?.len();
    let (items, meta) = hwp_read::items(file).map_err(|e| e.0)?;
    let n = |s: &str| s.chars().count();
    let mut paras = 0;
    let mut tables = 0;
    let mut chars = 0;
    for it in &items {
        match it {
            Item::Body(Block::P(v)) => {
                paras += 1;
                chars += n(v);
            }
            Item::Body(Block::Table(t)) => {
                tables += 1;
                chars += t.grid.iter().flatten().map(|c| n(c)).sum::<usize>();
            }
            Item::Header(a, b) | Item::Footer(a, b) | Item::Note(a, b) => chars += n(a) + n(b),
        }
    }
    let js = |s: &str| serde_json::to_string(s).unwrap_or_default();
    let mut fields = vec![("파일", js(file)), ("크기", size.to_string()), ("형식", js(&meta.format()))];
    match meta {
        Info::Hwp5 { compressed, sections, .. } => {
            fields.extend([("압축", compressed.to_string()), ("암호", "false".into()), ("배포용", "false".into()), ("구역", sections.to_string())]);
        }
        Info::Hwpx { sections } => fields.push(("구역", sections.to_string())),
    }
    fields.extend([("문단", paras.to_string()), ("표", tables.to_string()), ("글자", chars.to_string())]);
    let body: Vec<String> = fields.iter().map(|(k, v)| format!(" \"{k}\": {v}")).collect();
    let mut o = Outcome::default();
    o.print(&format!("{{
{}
}}", body.join(",
")));
    Ok(o)
}
