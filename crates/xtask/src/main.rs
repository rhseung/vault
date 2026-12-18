mod tokens;

use std::error::Error;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{Value, json};
use vault_core::registry;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["gen"] => generate(false),
        ["gen", "--check"] => generate(true),
        _ => Err("usage: cargo xtask gen [--check]".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr(), "xtask: {error}");
            ExitCode::FAILURE
        }
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn generate(check: bool) -> Result<(), Box<dyn Error>> {
    let root = root();
    let tokens = tokens::load(&root.join("catalog/design/tokens.toml"))?;
    let outputs = [
        (root.join("extension/src/generated/registry.ts"), registry_ts()?),
        (
            root.join("extension/src/ui/generated/tokens.css"),
            tokens::css(&tokens),
        ),
        (
            root.join("apple/Packages/VaultUI/Sources/VaultUI/Tokens/generated/Tokens.swift"),
            tokens::swift(&tokens),
        ),
    ];
    let mut stale = Vec::new();
    for (path, content) in outputs {
        if fs::read_to_string(&path).ok().as_deref() == Some(content.as_str()) {
            continue;
        }
        if check {
            stale.push(path.strip_prefix(&root).unwrap_or(&path).display().to_string());
        } else {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(&path, content)?;
        }
    }
    if stale.is_empty() {
        Ok(())
    } else {
        Err(format!("out of date, run `cargo xtask gen`: {}", stale.join(", ")).into())
    }
}

fn registry_ts() -> Result<String, Box<dyn Error>> {
    let ops: Vec<Value> = registry::ops()
        .iter()
        .map(|op| json!({ "id": op.id, "summary": op.summary, "kind": op.kind, "access": op.access }))
        .collect();
    let item_types = serde_json::to_string_pretty(&registry::item_types())?;
    let fill_kinds: Vec<&str> = registry::fill_kinds().iter().map(|k| k.id).collect();
    Ok(format!(
        "// cargo xtask gen이 vault-core 레지스트리에서 만든다. 손으로 고치지 않는다.\n\n\
         export const OPS = {} as const;\n\n\
         export type OpId = (typeof OPS)[number][\"id\"];\n\n\
         export const ITEM_TYPES = {item_types} as const;\n\n\
         export type ItemTypeId = (typeof ITEM_TYPES)[number][\"id\"];\n\n\
         export const FILL_KINDS = {} as const;\n\n\
         export type FillKind = (typeof FILL_KINDS)[number];\n",
        serde_json::to_string_pretty(&ops)?,
        serde_json::to_string_pretty(&fill_kinds)?,
    ))
}
