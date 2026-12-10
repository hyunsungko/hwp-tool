fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    hwp_kit::cli(&argv).emit()
}
