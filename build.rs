//! Puts the icon into the programs, which tools/icon.py makes, and lists the drawings of ships for the panel, which has
//! all of them inside.
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=src/icon/verseband.res");
    ships();
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        for what in ["bins", "examples"] { println!("cargo:rustc-link-arg-{what}={}/src/icon/verseband.res", std::env::var("CARGO_MANIFEST_DIR").unwrap()) }
    }
}

fn ships() {
    let folder = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("examples/panel/page/ships");
    println!("cargo:rerun-if-changed={}", folder.display());
    let mut names: Vec<String> = std::fs::read_dir(&folder).into_iter().flatten().filter_map(|file| file.ok()?.file_name().into_string().ok()).filter(|name| name.ends_with(".js")).collect();
    names.sort();
    let all: String = names.iter().map(|name| format!("({:?}, include_bytes!({:?})),", format!("ships/{name}"), folder.join(name))).collect();
    std::fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("ships.rs"), format!("&[{all}]")).unwrap();
}
