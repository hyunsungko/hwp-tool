mod actions;
mod hancom;
mod help;
mod jobs;
mod opts;
mod qa;
mod write;

use hwpa_out::Outcome;
use std::path::PathBuf;

fn here() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().and_then(|d| d.parent()).map(|d| d.to_path_buf()))
        .unwrap_or_default()
}

fn python(argv: &[String]) -> ! {
    let py = python_cmd();
    let exe = py.join(" ");
    let script = here().join("hwp_tool.py");
    match std::process::Command::new(&py[0]).args(&py[1..]).arg(&script).args(argv).status() {
        Ok(s) => std::process::exit(s.code().unwrap_or(1)),
        Err(e) => {
            eprintln!("hwpa: python을 띄우지 못함({exe}): {e}");
            std::process::exit(127)
        }
    }
}

fn bridge(cmd: Option<&str>) -> ! {
    let mut o = Outcome::default();
    match (cmd, hwpa_hancom::connect()) {
        (_, Err(_)) => o.print("한컴 다리: 꺼져 있음"),
        (Some("stop"), Ok(c)) => match c.shutdown() {
            Ok(()) => o.print("한컴 다리: 끔"),
            Err(e) => o = Outcome::fail(1, format!("한컴 다리를 끄지 못함: {e}")),
        },
        (_, Ok(mut c)) => match c.ping() {
            Ok(p) => o.print(&format!(
                "한컴 다리: 켜져 있음 · 서버 pid {} · 한컴 pid {} · 켠 한컴 {:?}",
                p.pid,
                p.hancom_pid.map_or("없음".into(), |x| x.to_string()),
                p.started
            )),
            Err(e) => o = Outcome::fail(1, format!("한컴 다리가 답하지 않음: {e}")),
        },
    }
    o.emit()
}

fn python_cmd() -> Vec<String> {
    hwpa_hancom::find_python().unwrap_or_else(|| vec![std::env::var("HWPA_PYTHON").unwrap_or_else(|_| "python".into())])
}

fn main() {
    let mut argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.first().map(String::as_str) == Some("bridge") {
        bridge(argv.get(1).map(String::as_str));
    }
    let mut native_only = false;
    let mut what = false;
    while let Some(a) = argv.first() {
        match a.as_str() {
            "--native-only" => native_only = true,
            "--what" => what = true,
            _ => break,
        }
        argv.remove(0);
    }
    let first = argv.first().map(String::as_str);
    let asks_help = match first {
        None => false,
        Some("-h" | "--help") => true,
        Some(_) => argv[1..].iter().any(|a| a == "-h" || a == "--help"),
    };
    let key = if matches!(first, Some("-h" | "--help")) { None } else { first };
    if let Some(t) = help::text(key).filter(|_| asks_help) {
        let mut o = Outcome::default();
        if what {
            o.print("native");
        } else {
            o.out = t.to_vec();
        }
        o.emit();
    }
    let plan = jobs::plan(&argv, &here());
    if what {
        let mut o = Outcome::default();
        o.print(match plan {
            Ok(_) => "native",
            Err(_) if hancom::bridgeable(&argv) => "bridge",
            Err(_) => "python",
        });
        o.say(&format!("python: {}", python_cmd().join(" ")));
        o.emit();
    }
    let reason = match plan {
        Ok(job) => match jobs::run(job, &here()) {
            Ok(o) => o.emit(),
            Err(why) => why,
        },
        Err(why) => why,
    };
    if native_only {
        Outcome::fail(70, format!("hwpa: 직접 하지 못함({reason})")).emit();
    }
    if hancom::bridgeable(&argv) {
        match hancom::cli(&argv) {
            Ok(o) => o.emit(),
            Err(hancom::CliFail::Broke(m)) => Outcome::fail(1, format!("hwpa: 한컴 일이 실패했습니다: {m}")).emit(),
            Err(hancom::CliFail::NoBridge) => {}
        }
    }
    python(&argv)
}
