fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    hwp2hwpx::cli(&argv).emit()
}
