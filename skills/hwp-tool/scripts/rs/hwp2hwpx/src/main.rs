mod body;
mod conv;
mod head;
mod ole;
mod rec;
mod xml;

use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        eprintln!("쓰는 법: hwp2hwpx <in.hwp> <out.hwpx>");
        std::process::exit(2);
    }
    let run = || -> rec::R<Vec<String>> { conv::Conv::new(&args[1])?.build(&args[2]) };
    match std::panic::catch_unwind(run) {
        Ok(Ok(warns)) => {
            let mut out = std::io::stdout().lock();
            for w in warns {
                let _ = writeln!(out, "{w}");
            }
        }
        Ok(Err(e)) => {
            eprintln!("{}", e.replace('\n', " "));
            std::process::exit(1);
        }
        Err(_) => {
            eprintln!("내부 오류(panic)");
            std::process::exit(1);
        }
    }
}
