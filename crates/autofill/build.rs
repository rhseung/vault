// build.rs는 vault-autofill의 IO 금지 규칙을 따르지 않는다. 번들 사이트 파일을 모아 코드에 넣는 일만 한다.
#![allow(clippy::disallowed_methods)]

use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn Error>> {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let dir = manifest.join("../../catalog/sites");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files: Vec<PathBuf> = match fs::read_dir(&dir) {
        Ok(entries) => entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "toml"))
            .collect(),
        Err(_) => Vec::new(),
    };
    files.sort();
    let mut out = String::from("pub(crate) const BUNDLED: &[(&str, &str)] = &[\n");
    for file in &files {
        let name = file.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let path = fs::canonicalize(file)?;
        writeln!(
            out,
            "    ({name:?}, include_str!({:?})),",
            path.display().to_string()
        )?;
    }
    out.push_str("];\n");
    let out_dir = PathBuf::from(std::env::var("OUT_DIR")?);
    fs::write(out_dir.join("sites.rs"), out)?;
    fs::write(
        out_dir.join("heuristics.rs"),
        heuristics(&manifest.join("src/heuristics"))?,
    )?;
    Ok(())
}

// 휴리스틱 하나 = src/heuristics/<이름>.rs 하나. 파일을 추가하면 등록이 끝난다.
fn heuristics(dir: &std::path::Path) -> Result<String, Box<dyn Error>> {
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "rs") && p.file_stem().is_some_and(|s| s != "mod"))
        .collect();
    files.sort();
    let mut out = String::new();
    let mut names = Vec::new();
    for file in &files {
        let name = file
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("bad file name")?
            .replace('-', "_");
        writeln!(
            out,
            "#[path = {:?}]\nmod {name};",
            fs::canonicalize(file)?.display().to_string()
        )?;
        names.push(name);
    }
    writeln!(out, "const REGISTERED: &[&Heuristic] = &[")?;
    for name in &names {
        writeln!(out, "    &{name}::HEURISTIC,")?;
    }
    out.push_str("];\n");
    Ok(out)
}
