//! Windows gives a program's main thread 1 MB of stack, Linux 8 MB. Opening
//! Pico's Freeplay from character select needs more than one, so both get 8.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") == "windows" {
        let arg = if var("CARGO_CFG_TARGET_ENV") == "msvc" { "/STACK:8388608" } else { "-Wl,--stack,8388608" };
        println!("cargo:rustc-link-arg-bins={arg}");
    }
}
