pub mod chart;
pub mod font;
pub mod md;
pub mod num;
pub mod paper;
pub mod plan;
pub mod report;

pub use hwpa_out::Outcome;

struct Args {
    input: String,
    style: String,
    cli: report::Cli,
    header: Option<String>,
    base_dir: String,
    tight: bool,
    numbers: Option<Vec<String>>,
    measure: bool,
    chart_only: bool,
}

fn parse(argv: &[String]) -> Result<Args, String> {
    let mut a = Args { input: String::new(), style: "report".into(), cli: report::Cli { theme: None, cover: None, toc: None },
                       header: None, base_dir: ".".into(), tight: false, numbers: None, measure: false, chart_only: false };
    let mut i = 0;
    let val = |i: &mut usize| -> Result<String, String> {
        *i += 1;
        argv.get(*i).cloned().ok_or_else(|| format!("{} 다음에 값이 없습니다", argv[*i - 1]))
    };
    while i < argv.len() {
        match argv[i].as_str() {
            "--style" => a.style = val(&mut i)?,
            "--cover" => a.cli.cover = Some("yes".into()),
            "--toc" => {
                if argv.get(i + 1).map_or(false, |s| !s.starts_with("--")) {
                    a.cli.toc = Some(val(&mut i)?);
                } else {
                    a.cli.toc = Some("1".into());
                }
            }
            "--theme" => a.cli.theme = Some(val(&mut i)?),
            "--header" => a.header = Some(val(&mut i)?),
            "--base-dir" => a.base_dir = val(&mut i)?,
            "--tight" => a.tight = true,
            "--toc-numbers" => {
                let v = val(&mut i)?;
                a.numbers = Some(if v.is_empty() { vec![] } else { v.split(',').map(String::from).collect() });
            }
            "--measure" => a.measure = true,
            "--chart-only" => a.chart_only = true,
            s if s.starts_with("--") => return Err(format!("미지원: 선택 {s}")),
            s => a.input = s.to_string(),
        }
        i += 1;
    }
    if a.input.is_empty() {
        return Err("쓰는 법: md2ops <in.md> [--style report|paper] [--cover] [--toc N] [--theme 이름|#hex] [--header 글] [--base-dir 폴더] [--tight] [--toc-numbers n1,n2]".into());
    }
    if a.style != "report" && a.style != "paper" {
        return Err(format!("미지원: style {}", a.style));
    }
    Ok(a)
}

pub fn run(argv: &[String]) -> Result<String, String> {
    let a = parse(argv)?;
    let src = std::fs::read_to_string(&a.input).map_err(|e| format!("{}: {e}", a.input))?;
    if a.chart_only {
        let t = report::theme_of(a.cli.theme.as_deref())?;
        let c = chart::render_block(&src, &t.chart)?;
        return Ok(format!("{}\t{}\t{}", c.path.display(), c.caption, c.width_mm));
    }
    if a.measure {
        let mut out = Vec::new();
        for line in src.split('\n') {
            if line.is_empty() {
                continue;
            }
            let (bold, text) = line.split_once('\t').unwrap_or(("0", line));
            let f = font::face(bold == "1").as_ref().ok_or("글꼴 없음")?;
            out.push(serde_json::json!(f.length(text)));
        }
        return Ok(serde_json::to_string(&out).unwrap());
    }
    let ops = if a.style == "paper" {
        paper::to_paper_ops(&src, a.header.as_deref(), &a.base_dir)?
    } else {
        report::to_ops(&src, a.header.as_deref(), &a.base_dir, &a.cli, a.numbers.as_deref(), a.tight)?
    };
    Ok(serde_json::to_string(&ops).unwrap())
}

pub fn cli(argv: &[String]) -> Outcome {
    match run(argv) {
        Ok(s) => Outcome { out: s.into_bytes(), ..Default::default() },
        Err(e) => Outcome::fail(2, e),
    }
}
