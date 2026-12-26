fn main() {
    println!("cargo:rerun-if-changed=assets/cleanslate.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/cleanslate.ico")
            .compile()
            .expect("compile the CleanSlate Windows icon resource");
    }
    // ONNX Runtime's prebuilt CoreML code calls `__isPlatformVersionAtLeast`, which lives in
    // clang's runtime library. Rust links without it, and the optimized Mac build then fails.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg=-fapple-link-rtlib");
    }
}
