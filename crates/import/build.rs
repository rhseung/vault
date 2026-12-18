// build.rs는 해석기 쪽이라 IO 금지 규칙을 따르지 않는다.
#![allow(clippy::disallowed_methods)]

use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

// formats/의 파일 하나가 가져오기 형식 하나다. 파일을 추가하면 FORMATS에 오른다.
fn main() -> Result<(), Box<dyn Error>> {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?).join("src/formats");
    println!("cargo::rerun-if-changed={}", dir.display());
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    files.retain(|p| p.extension().is_some_and(|e| e == "rs"));
    files.sort();

    let mut code = String::from("pub mod formats {\n");
    let mut entries = Vec::new();
    for file in &files {
        let module = file
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("unreadable file name")?
            .replace('-', "_");
        writeln!(
            code,
            "    #[path = {:?}]\n    pub mod {module};",
            file.display().to_string()
        )?;
        entries.push(format!("&formats::{module}::FORMAT"));
    }
    writeln!(
        code,
        "}}\npub static FORMATS: &[&Format] = &[{}];",
        entries.join(", ")
    )?;
    fs::write(PathBuf::from(std::env::var("OUT_DIR")?).join("formats.rs"), code)?;
    Ok(())
}
