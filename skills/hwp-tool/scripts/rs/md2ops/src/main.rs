fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    md2ops::cli(&argv).emit()
}
