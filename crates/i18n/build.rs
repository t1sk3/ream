//! Builds every translation in `po/` into the program.

use std::{env, fs, path::Path};

fn main() {
    let folder = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("po");
    println!("cargo::rerun-if-changed={}", folder.display());
    let mut files: Vec<_> = fs::read_dir(&folder)
        .unwrap()
        .filter_map(|it| it.ok().map(|it| it.path()))
        .filter(|it| it.extension().is_some_and(|it| it == "po"))
        .collect();
    files.sort();
    let mut code = String::from("pub static LANGUAGES: &[(&str, &str)] = &[\n");
    for file in files {
        println!("cargo::rerun-if-changed={}", file.display());
        let code_name = file.file_stem().unwrap().to_string_lossy();
        code += &format!("    ({code_name:?}, include_str!({:?})),\n", file.display());
    }
    code += "];\n";
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("languages.rs");
    fs::write(out, code).unwrap();
}
