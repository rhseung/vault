use std::fs;
use std::io::{self, IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{Value, json};
use toml_edit::{DocumentMut, InlineTable, Item, Table};
use vault_core::env::manifest::{self, Manifest, Source};
use vault_core::registry::Caller;
use vault_core::wire::{Request, Response};
use zeroize::Zeroizing;

use crate::client::{Socket, Transport};
use crate::output;
use crate::refs::Failure;

#[derive(Debug)]
pub struct Project {
    pub file: PathBuf,
    pub manifest: Manifest,
}

pub fn find(start: &Path) -> Result<Option<Project>, Failure> {
    for dir in start.ancestors() {
        let file = dir.join(manifest::FILE);
        if !file.is_file() {
            continue;
        }
        let mut manifest = parse(&file)?;
        let local = dir.join(manifest::LOCAL_FILE);
        if local.is_file() {
            manifest = manifest.overlay(parse(&local)?);
        }
        return Ok(Some(Project { file, manifest }));
    }
    Ok(None)
}

fn parse(file: &Path) -> Result<Manifest, Failure> {
    let text = fs::read_to_string(file).map_err(Failure::Io)?;
    Manifest::parse(&text).map_err(|e| Failure::Usage(format!("{}: {e}", file.display())))
}

pub fn profile(flag: Option<&str>) -> Option<String> {
    flag.map(str::to_owned)
        .or_else(|| std::env::var("VAULT_PROFILE").ok().filter(|p| !p.is_empty()))
}

pub struct SetOptions<'a> {
    pub name: &'a str,
    pub profile: Option<&'a str>,
    pub if_absent: bool,
    pub from_stdin: bool,
}

pub fn set(options: &SetOptions<'_>) -> Result<ExitCode, Failure> {
    let cwd = std::env::current_dir().map_err(Failure::Io)?;
    let project =
        find(&cwd)?.ok_or_else(|| Failure::Usage(format!("no {} here or above", manifest::FILE)))?;
    let name = options.name;
    let valid = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !valid {
        return Err(Failure::Usage(format!(
            "`{name}` is not an environment variable name"
        )));
    }
    let existing = project
        .manifest
        .env_for(options.profile)
        .map_err(|e| Failure::Usage(e.to_string()))?
        .get(name)
        .map(|entry| entry.source());
    if options.if_absent && existing.as_ref().is_some_and(|s| *s != Source::Missing) {
        return Ok(output::print(&json!({ "name": name, "changed": false })));
    }
    let value = read_value(name, options.from_stdin)?;
    let mut socket = Socket::from_env().map_err(|_| Failure::Daemon)?;
    if let Some(Source::Reference(reference)) = existing {
        call(
            &mut socket,
            "ref.write",
            json!({ "ref": reference, "value": value.as_str() }),
        )?;
        return Ok(output::print(
            &json!({ "name": name, "ref": reference, "changed": true }),
        ));
    }
    let vault = &project.manifest.project.vault;
    let status = call(&mut socket, "daemon.status", json!({}))?;
    let open = status.get("vault").and_then(Value::as_str).unwrap_or_default();
    if !open.eq_ignore_ascii_case(vault) {
        return Err(Failure::Usage(format!(
            "vault `{vault}` is not open in vaultd (it has `{open}`)"
        )));
    }
    let mut fields = json!({ "token": value.as_str() });
    if !project.manifest.project.name.is_empty() {
        fields["service"] = json!(project.manifest.project.name);
    }
    let created = call(
        &mut socket,
        "item.create",
        json!({ "type": "api-token", "title": name, "fields": fields }),
    )?;
    let id = created.get("id").and_then(Value::as_str).unwrap_or_default();
    let reference = format!("vault://{open}/{id}/token");
    write_reference(&project.file, options.profile, name, &reference)?;
    Ok(output::print(
        &json!({ "name": name, "ref": reference, "changed": true }),
    ))
}

// 값은 인자로 받지 않는다. 셸 기록과 프로세스 목록에 남기 때문이다.
fn read_value(name: &str, from_stdin: bool) -> Result<Zeroizing<String>, Failure> {
    let mut value = Zeroizing::new(String::new());
    if from_stdin || !io::stdin().is_terminal() {
        io::stdin().read_to_string(&mut value).map_err(Failure::Io)?;
        let trimmed = value.trim_end_matches(['\n', '\r']).len();
        value.truncate(trimmed);
    } else {
        *value = rpassword::prompt_password(format!("{name}: ")).map_err(Failure::Io)?;
    }
    if value.is_empty() {
        return Err(Failure::Usage(format!("no value for `{name}`")));
    }
    Ok(value)
}

fn call(socket: &mut Socket, op: &str, input: Value) -> Result<Value, Failure> {
    let request = Request {
        op: op.into(),
        input,
        caller: Caller::Human,
    };
    match socket.send(&request).map_err(|_| Failure::Daemon)? {
        Response::Ok(value) => Ok(value),
        other => Err(Failure::Response(other)),
    }
}

pub fn write_reference(
    file: &Path,
    profile: Option<&str>,
    name: &str,
    reference: &str,
) -> Result<(), Failure> {
    let text = fs::read_to_string(file).map_err(Failure::Io)?;
    let updated = with_reference(&text, profile, name, reference)?;
    let tmp = file.with_extension("toml.tmp");
    fs::write(&tmp, updated).map_err(Failure::Io)?;
    fs::rename(&tmp, file).map_err(Failure::Io)
}

fn with_reference(text: &str, profile: Option<&str>, name: &str, reference: &str) -> Result<String, Failure> {
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| Failure::Usage(e.to_string()))?;
    let env = match profile {
        None => table(doc.as_table_mut(), "env", false)?,
        Some(profile) => {
            let profiles = table(doc.as_table_mut(), "profiles", true)?;
            let profile = table(profiles, profile, true)?;
            table(profile, "env", false)?
        }
    };
    match env.get_mut(name) {
        Some(Item::Value(toml_edit::Value::InlineTable(entry))) => {
            entry.remove("value");
            entry.remove("sealed");
            entry.insert("ref", reference.into());
            entry.fmt();
        }
        Some(Item::Table(entry)) => {
            entry.remove("value");
            entry.remove("sealed");
            entry.insert("ref", toml_edit::value(reference));
        }
        _ => {
            let mut entry = InlineTable::new();
            entry.insert("ref", reference.into());
            env.insert(name, Item::Value(entry.into()));
        }
    }
    Ok(doc.to_string())
}

fn table<'a>(parent: &'a mut Table, key: &str, implicit: bool) -> Result<&'a mut Table, Failure> {
    let item = parent.entry(key).or_insert_with(|| {
        let mut table = Table::new();
        table.set_implicit(implicit);
        Item::Table(table)
    });
    item.as_table_mut()
        .ok_or_else(|| Failure::Usage(format!("`{key}` in {} is not a table", manifest::FILE)))
}

#[cfg(test)]
mod tests {
    use super::with_reference;

    #[test]
    fn adds_and_replaces_references_keeping_the_rest() {
        let text = "# folio\n[project]\nname = \"folio\"\n\n[env]\nPORT = { value = 3000, type = \"number\" } # local\nAPI = { value = \"x\", agent = \"proxy\" }\n";
        let added =
            with_reference(text, None, "DATABASE_URL", "vault://personal/a/token").unwrap_or_default();
        assert!(added.contains("# folio"));
        assert!(added.contains("PORT = { value = 3000, type = \"number\" } # local"));
        assert!(added.contains("DATABASE_URL = { ref = \"vault://personal/a/token\" }"));
        let replaced = with_reference(&added, None, "API", "vault://personal/b/token").unwrap_or_default();
        assert!(replaced.contains("API = { agent = \"proxy\", ref = \"vault://personal/b/token\" }"));
        let profiled =
            with_reference(text, Some("production"), "API", "vault://personal/c/token").unwrap_or_default();
        assert!(profiled.contains("[profiles.production.env]"));
        assert!(!profiled.contains("[profiles]\n"));
    }
}
