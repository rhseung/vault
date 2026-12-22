use std::collections::BTreeMap;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{Value, json};
use toml_edit::{DocumentMut, InlineTable, value};
use vault_core::env::manifest::PluginSource;
use vault_core::model::Secret;
use zeroize::Zeroizing;

use crate::client::Socket;
use crate::output;
use crate::project::{self, Project};
use crate::refs::{Failure, resolve};
use crate::runtime::store::{self, Revoked};
use crate::runtime::{self, LuaPlugin, RuntimeError};

fn failure(error: &RuntimeError) -> Failure {
    Failure::Usage(error.to_string())
}

fn here() -> Result<(Project, PathBuf), Failure> {
    let cwd = std::env::current_dir().map_err(Failure::Io)?;
    let found =
        project::find(&cwd)?.ok_or_else(|| Failure::Usage("no vault.toml here; run vault init".into()))?;
    let root = PathBuf::from(project::root(Some(&found), &cwd));
    Ok((found, root))
}

pub fn is_git_spec(spec: &str) -> bool {
    spec.contains('/') && spec.contains('#')
}

fn write_plugin(found: &Project, name: &str, entry: toml_edit::Value) -> Result<(), Failure> {
    let text = std::fs::read_to_string(&found.file).map_err(Failure::Io)?;
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e| Failure::Usage(format!("{}: {e}", found.file.display())))?;
    let plugins = doc
        .entry("plugins")
        .or_insert_with(|| toml_edit::Item::Table(toml_edit::Table::new()))
        .as_table_like_mut()
        .ok_or_else(|| Failure::Usage("[plugins] must be a table".into()))?;
    plugins.insert(name, toml_edit::Item::Value(entry));
    std::fs::write(&found.file, doc.to_string()).map_err(Failure::Io)
}

// `vault plugin add owner/repo#tag`: 고정 태그만 받고, 받은 파일의 SHA-256을 보여 준다.
pub fn add_git(spec: &str, name: Option<&str>) -> Result<ExitCode, Failure> {
    let (found, root) = here()?;
    let source = PluginSource::Git(spec.to_owned());
    let git = source
        .git()
        .ok_or_else(|| Failure::Usage("use owner/repo#tag with a fixed tag".into()))?;
    let name = name.map_or_else(
        || {
            git.repo
                .trim_start_matches("vault-plugin-")
                .trim_start_matches("vault-")
                .to_owned()
        },
        str::to_owned,
    );
    write_plugin(
        &found,
        &name,
        value(spec).into_value().unwrap_or_else(|_| spec.into()),
    )?;
    let (found, _) = here()?;
    let fetched = runtime::fetch(&root, &found.manifest).map_err(|e| failure(&e))?;
    let sha = fetched.iter().find(|(n, _)| *n == name).map(|(_, s)| s.clone());
    Ok(output::print(
        &json!({ "plugin": name, "source": spec, "sha256": sha }),
    ))
}

pub fn link(path: &str, name: Option<&str>) -> Result<ExitCode, Failure> {
    let (found, root) = here()?;
    let absolute = std::fs::canonicalize(path).map_err(Failure::Io)?;
    let relative = absolute
        .strip_prefix(&root)
        .map_or_else(|_| absolute.clone(), Path::to_path_buf);
    let name = name.map_or_else(
        || {
            let stem = if absolute.is_dir() {
                absolute.file_name()
            } else {
                absolute.file_stem()
            };
            stem.and_then(|s| s.to_str()).unwrap_or("plugin").to_owned()
        },
        str::to_owned,
    );
    let source = PluginSource::Path {
        path: relative.display().to_string(),
    };
    let file = runtime::plugin_file(&root, &source).ok_or_else(|| Failure::Usage("bad path".into()))?;
    let text = std::fs::read_to_string(&file).map_err(Failure::Io)?;
    LuaPlugin::load(&name, &text).map_err(|e| failure(&e))?;
    let mut table = InlineTable::new();
    table.insert("path", relative.display().to_string().into());
    write_plugin(&found, &name, toml_edit::Value::InlineTable(table))?;
    Ok(output::print(&json!({ "plugin": name, "path": relative })))
}

pub fn fetch() -> Result<ExitCode, Failure> {
    let (found, root) = here()?;
    let fetched = runtime::fetch(&root, &found.manifest).map_err(|e| failure(&e))?;
    let plugins: Vec<Value> = fetched
        .into_iter()
        .map(|(name, sha)| json!({ "plugin": name, "sha256": sha }))
        .collect();
    Ok(output::print(&json!({ "fetched": plugins })))
}

pub fn project_summary() -> Value {
    let Ok(cwd) = std::env::current_dir() else {
        return Value::Null;
    };
    let Ok(Some(found)) = project::find(&cwd) else {
        return Value::Null;
    };
    let m = &found.manifest;
    json!({
        "plugins": m.plugins.keys().collect::<Vec<_>>(),
        "providers": m.providers.keys().collect::<Vec<_>>(),
        "leases": m.leases.keys().collect::<Vec<_>>(),
    })
}

fn filled(found: &Project, providers: &[&str], leases: &[&str]) -> Result<BTreeMap<String, Secret>, Failure> {
    let mut out = BTreeMap::new();
    let mut socket = None;
    for config in runtime::configs(&found.manifest, providers, leases) {
        for (slot, reference) in config.references() {
            let socket = match &mut socket {
                Some(socket) => socket,
                None => socket.insert(Socket::from_env().map_err(|_| Failure::Daemon)?),
            };
            out.insert(slot, resolve(socket, &reference)?);
        }
    }
    Ok(out)
}

// provider는 test를 부르고, lease는 한 번 발급해 바로 회수한다. 값은 보여 주지 않는다.
pub fn test(name: &str) -> Result<ExitCode, Failure> {
    let (found, root) = here()?;
    if found.manifest.providers.contains_key(name) {
        let filled = filled(&found, &[name], &[])?;
        let provider = runtime::provider(&root, &found.manifest, name, &filled).map_err(|e| failure(&e))?;
        provider.test().map_err(|e| failure(&e))?;
        return Ok(output::print(&json!({ "provider": name, "ok": true })));
    }
    if found.manifest.leases.contains_key(name) {
        let filled = filled(&found, &[], &[name])?;
        let lease = runtime::lease(&root, &found.manifest, name, &filled).map_err(|e| failure(&e))?;
        let minted = lease.mint().map_err(|e| failure(&e))?;
        let revoked = lease.revoke(&minted);
        revoked.map_err(|e| failure(&e))?;
        return Ok(output::print(
            &json!({ "lease": name, "ok": true, "expires_ms": minted.expires_ms }),
        ));
    }
    Err(Failure::Usage(format!(
        "no provider or lease `{name}` in vault.toml"
    )))
}

fn stdin_value() -> Result<Secret, Failure> {
    let mut text = Zeroizing::new(String::new());
    io::stdin().read_to_string(&mut text).map_err(Failure::Io)?;
    Ok(Secret::new(text.trim_end_matches(['\n', '\r'])))
}

pub fn put(provider: &str, key: &str) -> Result<ExitCode, Failure> {
    let (found, root) = here()?;
    let value = stdin_value()?;
    let filled = filled(&found, &[provider], &[])?;
    let p = runtime::provider(&root, &found.manifest, provider, &filled).map_err(|e| failure(&e))?;
    p.put(key, &value).map_err(|e| failure(&e))?;
    Ok(output::print(
        &json!({ "provider": provider, "key": key, "stored": true }),
    ))
}

pub fn encrypt(provider: &str) -> Result<ExitCode, Failure> {
    let (found, root) = here()?;
    let value = stdin_value()?;
    let filled = filled(&found, &[provider], &[])?;
    let p = runtime::provider(&root, &found.manifest, provider, &filled).map_err(|e| failure(&e))?;
    match p.encrypt(&value).map_err(|e| failure(&e))? {
        Some(ciphertext) => Ok(output::print(
            &json!({ "provider": provider, "ciphertext": ciphertext }),
        )),
        None => Err(Failure::Usage(format!("provider `{provider}` cannot encrypt"))),
    }
}

pub fn lease_command(matches: &clap::ArgMatches) -> ExitCode {
    match matches.subcommand() {
        Some(("ls", _)) => {
            let leases: Vec<Value> = store::list().into_iter().map(|r| json!(r)).collect();
            output::print(&json!({ "leases": leases }))
        }
        Some(("revoke", sub)) => {
            let id = sub.get_one::<String>("id").map_or("", String::as_str);
            match store::revoke(id) {
                Revoked::Stopped(record) => {
                    output::print(&json!({ "revoked": record.id, "lease": record.lease }))
                }
                Revoked::Missing => output::fail("not_found", &format!("no active lease `{id}`"), 1),
            }
        }
        _ => output::fail("usage", "unknown lease command", 2),
    }
}
