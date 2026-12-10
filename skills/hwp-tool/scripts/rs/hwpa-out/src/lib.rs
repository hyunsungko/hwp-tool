use std::io::Write;

#[derive(Default)]
pub struct Outcome {
    pub out: Vec<u8>,
    pub err: String,
    pub code: i32,
}

impl Outcome {
    pub fn fail(code: i32, err: impl Into<String>) -> Outcome {
        let mut err = err.into();
        if !err.ends_with('\n') {
            err.push('\n');
        }
        Outcome { out: Vec::new(), err, code }
    }

    pub fn say(&mut self, line: &str) {
        self.err.push_str(line);
        self.err.push('\n');
    }

    pub fn print(&mut self, line: &str) {
        self.out.extend_from_slice(line.as_bytes());
        self.out.push(b'\n');
    }

    pub fn emit(self) -> ! {
        let mut so = std::io::stdout().lock();
        let _ = so.write_all(&self.out);
        let _ = so.flush();
        let mut se = std::io::stderr().lock();
        let _ = se.write_all(self.err.as_bytes());
        let _ = se.flush();
        std::process::exit(self.code)
    }
}
