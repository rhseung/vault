// build.rs는 해석기 쪽이라 vault-core의 IO 금지 규칙을 따르지 않는다.
#![allow(clippy::disallowed_methods)]

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

const FRAME_MODULES: &[&str] = &["crypto", "model", "registry", "wire"];

#[derive(Deserialize)]
struct Text {
    ko: String,
    en: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemType {
    id: String,
    cxf: Vec<String>,
    icon: String,
    name: Text,
    #[serde(default)]
    sections: Vec<Section>,
    fields: Vec<Field>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Section {
    id: String,
    label: Text,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Field {
    id: String,
    kind: String,
    fill: Option<String>,
    cxf: Option<String>,
    section: Option<String>,
    label: Text,
}

// CXF 항목 유형 이름. 타입 파일의 cxf는 이 목록 안에서만 고른다.
const CXF_TYPES: &[&str] = &[
    "address",
    "api-key",
    "basic-auth",
    "credit-card",
    "custom-fields",
    "drivers-license",
    "identity-document",
    "note",
    "passkey",
    "passport",
    "person-name",
    "ssh-key",
    "totp",
    "wifi",
];

#[derive(Deserialize)]
struct Keywords {
    ko: Vec<String>,
    en: Vec<String>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let out = PathBuf::from(std::env::var("OUT_DIR")?);
    let catalog = manifest.join("../../catalog");

    let fill_kinds = fill_kinds(&catalog.join("fill-kinds"))?;
    let mut code = String::new();
    write_fill_kinds(&mut code, &fill_kinds)?;
    write_item_types(&mut code, &catalog.join("item-types"), &fill_kinds)?;
    fs::write(out.join("catalog.rs"), code)?;

    fs::write(out.join("areas.rs"), areas(&manifest.join("src"))?)?;
    Ok(())
}

fn toml_files(dir: &Path) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    println!("cargo::rerun-if-changed={}", dir.display());
    let mut files: Vec<PathBuf> = fs::read_dir(dir)?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    files.retain(|p| p.extension().is_some_and(|e| e == "toml"));
    files.sort();
    Ok(files)
}

fn fill_kinds(dir: &Path) -> Result<BTreeMap<String, Keywords>, Box<dyn Error>> {
    let mut kinds = BTreeMap::new();
    for file in toml_files(dir)? {
        let parsed: BTreeMap<String, Keywords> = toml::from_str(&fs::read_to_string(&file)?)?;
        for (id, keywords) in parsed {
            if kinds.insert(id.clone(), keywords).is_some() {
                return Err(format!("fill kind `{id}` is declared twice").into());
            }
        }
    }
    Ok(kinds)
}

fn write_fill_kinds(code: &mut String, kinds: &BTreeMap<String, Keywords>) -> Result<(), Box<dyn Error>> {
    writeln!(
        code,
        "pub static FILL_KINDS: &[crate::registry::FillKindSpec] = &["
    )?;
    for (id, k) in kinds {
        writeln!(
            code,
            "    crate::registry::FillKindSpec {{ id: {id:?}, ko: &{:?}, en: &{:?} }},",
            k.ko, k.en
        )?;
    }
    writeln!(code, "];")?;
    Ok(())
}

fn pascal(kebab: &str) -> String {
    kebab
        .split('-')
        .map(|part| {
            let mut chars = part.chars();
            chars
                .next()
                .map_or_default(|c| c.to_ascii_uppercase().to_string() + chars.as_str())
        })
        .collect()
}

fn write_item_types(
    code: &mut String,
    dir: &Path,
    fill_kinds: &BTreeMap<String, Keywords>,
) -> Result<(), Box<dyn Error>> {
    let mut seen = BTreeSet::new();
    writeln!(
        code,
        "pub static ITEM_TYPES: &[crate::registry::ItemTypeSpec] = &["
    )?;
    for file in toml_files(dir)? {
        let t: ItemType = toml::from_str(&fs::read_to_string(&file)?)?;
        if file.file_stem().and_then(|s| s.to_str()) != Some(t.id.as_str()) {
            return Err(format!("{} must declare id = {:?}", file.display(), file.file_stem()).into());
        }
        if !seen.insert(t.id.clone()) {
            return Err(format!("item type `{}` is declared twice", t.id).into());
        }
        writeln!(code, "    crate::registry::ItemTypeSpec {{")?;
        for cxf in &t.cxf {
            if !CXF_TYPES.contains(&cxf.as_str()) {
                return Err(format!("item type `{}`: unknown CXF type `{cxf}`", t.id).into());
            }
        }
        writeln!(
            code,
            "        id: {:?}, cxf: &{:?}, icon: {:?},",
            t.id, t.cxf, t.icon
        )?;
        writeln!(
            code,
            "        name: crate::registry::Text {{ ko: {:?}, en: {:?} }},",
            t.name.ko, t.name.en
        )?;
        writeln!(code, "        sections: &[")?;
        let mut section_ids = BTreeSet::new();
        for section in &t.sections {
            if !section_ids.insert(&section.id) {
                return Err(format!("item type `{}` declares section `{}` twice", t.id, section.id).into());
            }
            writeln!(
                code,
                "            crate::registry::SectionSpec {{ id: {:?}, label: crate::registry::Text {{ ko: {:?}, en: {:?} }} }},",
                section.id, section.label.ko, section.label.en
            )?;
        }
        writeln!(code, "        ],")?;
        writeln!(code, "        fields: &[")?;
        let mut field_ids = BTreeSet::new();
        for f in &t.fields {
            if !field_ids.insert(&f.id) {
                return Err(format!("item type `{}` declares field `{}` twice", t.id, f.id).into());
            }
            if let Some(fill) = &f.fill
                && !fill_kinds.contains_key(fill)
            {
                return Err(format!(
                    "item type `{}` field `{}`: unknown fill kind `{fill}`",
                    t.id, f.id
                )
                .into());
            }
            if let Some(section) = &f.section
                && !section_ids.contains(section)
            {
                return Err(format!(
                    "item type `{}` field `{}`: unknown section `{section}`",
                    t.id, f.id
                )
                .into());
            }
            if let Some(cxf) = &f.cxf {
                let credential = cxf.split('.').next().unwrap_or_default();
                if credential != "scope" && !t.cxf.iter().any(|c| c == credential) {
                    return Err(format!(
                        "item type `{}` field `{}`: `{cxf}` is not one of the type's CXF types",
                        t.id, f.id
                    )
                    .into());
                }
            }
            writeln!(
                code,
                "            crate::registry::FieldSpec {{ id: {:?}, kind: crate::registry::FieldKind::{}, fill: {:?}, cxf: {:?}, section: {:?}, label: crate::registry::Text {{ ko: {:?}, en: {:?} }} }},",
                f.id,
                pascal(&f.kind),
                f.fill,
                f.cxf,
                f.section,
                f.label.ko,
                f.label.en
            )?;
        }
        writeln!(code, "        ],")?;
        writeln!(code, "    }},")?;
    }
    writeln!(code, "];")?;
    Ok(())
}

// 영역 폴더의 파일은 모두 모듈이 되고, #[action]·#[query]가 붙은 파일은 레지스트리에 오른다.
// mod.rs나 목록 파일을 손으로 고치지 않게 하려는 것이다.
fn areas(src: &Path) -> Result<String, Box<dyn Error>> {
    println!("cargo::rerun-if-changed={}", src.display());
    let mut areas: Vec<PathBuf> = fs::read_dir(src)?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    areas.retain(|p| {
        p.is_dir()
            && p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| !FRAME_MODULES.contains(&n))
    });
    areas.sort();

    let mut code = String::new();
    let mut ops = Vec::new();
    for area in &areas {
        println!("cargo::rerun-if-changed={}", area.display());
        let area_name = name(area)?;
        let mut files: Vec<PathBuf> = fs::read_dir(area)?
            .map(|entry| entry.map(|e| e.path()))
            .collect::<Result<_, _>>()?;
        files.retain(|p| p.extension().is_some_and(|e| e == "rs"));
        files.sort();
        writeln!(code, "pub mod {area_name} {{")?;
        for file in &files {
            let module = name(file)?;
            writeln!(
                code,
                "    #[path = {:?}]\n    pub mod {module};",
                file.display().to_string()
            )?;
            let source = fs::read_to_string(file)?;
            if source.contains("#[action(") || source.contains("#[query(") {
                ops.push(format!("&{area_name}::{module}::SPEC"));
            }
        }
        writeln!(code, "}}")?;
    }
    writeln!(
        code,
        "pub(crate) static OPS: &[&registry::OpSpec] = &[{}];",
        ops.join(", ")
    )?;
    Ok(code)
}

fn name(path: &Path) -> Result<String, Box<dyn Error>> {
    path.file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.replace('-', "_"))
        .ok_or_else(|| format!("unreadable name: {}", path.display()).into())
}
