pub mod body;
pub mod conv;
pub mod head;
pub mod ole;
pub mod rec;
pub mod xml;

pub use hwpa_out::Outcome;

pub fn convert(src: &str, dst: &str) -> Result<Vec<String>, String> {
    match std::panic::catch_unwind(|| conv::Conv::new(src)?.build(dst)) {
        Ok(Ok(warns)) => Ok(warns),
        Ok(Err(e)) => Err(e.replace('\n', " ")),
        Err(_) => Err("내부 오류(panic)".into()),
    }
}

pub fn cli(argv: &[String]) -> Outcome {
    let [src, dst] = argv else { return Outcome::fail(2, "쓰는 법: hwp2hwpx <in.hwp> <out.hwpx>") };
    match convert(src, dst) {
        Ok(warns) => {
            let mut o = Outcome::default();
            for w in warns {
                o.print(&w);
            }
            o
        }
        Err(e) => Outcome::fail(1, e),
    }
}
