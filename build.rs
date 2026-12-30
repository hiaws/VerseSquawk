//! Puts the icon into the programs. tools/icon.py makes the file.
fn main() {
    println!("cargo:rerun-if-changed=src/icon/versesquawk.res");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        for what in ["bins", "examples"] { println!("cargo:rustc-link-arg-{what}={}/src/icon/versesquawk.res", std::env::var("CARGO_MANIFEST_DIR").unwrap()) }
    }
}
