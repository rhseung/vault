use std::fs;
use std::io::{self, IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{Value, json};
use toml_edit::{DocumentMut, InlineTable, Item, Table};
use vault_core::env::manifest::{self, Manifest, Source};
use vault_core::wire::{Request, Response};
use zeroize::Zeroizing;

use crate::client::{self, Socket, Transport};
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

pub fn read_manifest(file: &Path) -> Result<Manifest, Failure> {
    parse(file)
}

fn parse(file: &Path) -> Result<Manifest, Failure> {
    let text = fs::read_to_string(file).map_err(Failure::Io)?;
    Manifest::parse(&text).map_err(|e| Failure::Usage(format!("{}: {e}", file.display())))
}

// grant는 이 경로로 프로젝트를 가린다. vault.toml이 있는 폴더, 없으면 지금 폴더다.
pub fn root(found: Option<&Project>, cwd: &Path) -> String {
    let dir = found.and_then(|p| p.file.parent()).unwrap_or(cwd);
    dir.canonicalize()
        .unwrap_or_else(|_| dir.to_path_buf())
        .display()
        .to_string()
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
    let reference = create_secret(&mut socket, &project.manifest, name, &value)?;
    write_entry(
        &project.file,
        options.profile,
        name,
        EntryValue::Reference(&reference),
    )?;
    Ok(output::print(
        &json!({ "name": name, "ref": reference, "changed": true }),
    ))
}

pub fn create_secret(
    socket: &mut Socket,
    manifest: &Manifest,
    name: &str,
    value: &str,
) -> Result<String, Failure> {
    let vault = &manifest.project.vault;
    let status = call(socket, "daemon.status", json!({}))?;
    let open = status.get("vault").and_then(Value::as_str).unwrap_or_default();
    if !open.eq_ignore_ascii_case(vault) {
        return Err(Failure::Usage(format!(
            "vault `{vault}` is not open in vaultd (it has `{open}`)"
        )));
    }
    let mut fields = json!({ "token": value });
    if !manifest.project.name.is_empty() {
        fields["service"] = json!(manifest.project.name);
    }
    let created = call(
        socket,
        "item.create",
        json!({ "type": "api-token", "title": name, "fields": fields }),
    )?;
    let id = created.get("id").and_then(Value::as_str).unwrap_or_default();
    Ok(format!("vault://{open}/{id}/token"))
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

pub fn call(socket: &mut Socket, op: &str, input: Value) -> Result<Value, Failure> {
    let request = Request {
        op: op.into(),
        input,
        caller: client::caller(),
    };
    match socket.send(&request).map_err(|_| Failure::Daemon)? {
        Response::Ok(value) => Ok(value),
        other => Err(Failure::Response(other)),
    }
}

#[derive(Debug, Clone, Copy)]
pub enum EntryValue<'a> {
    Reference(&'a str),
    Plain(&'a str),
    Sealed { armored: &'a str, from: Option<&'a str> },
}

// .env에서 옮겨 온 주석. before는 키 앞 줄들(줄마다 \n으로 끝남), after는 값 뒤 `# ...`.
#[derive(Debug, Default)]
pub struct Notes {
    pub before: String,
    pub after: Option<String>,
}

pub fn write_entry(
    file: &Path,
    profile: Option<&str>,
    name: &str,
    value: EntryValue<'_>,
) -> Result<(), Failure> {
    write_noted_entry(file, profile, name, value, None)
}

pub fn write_noted_entry(
    file: &Path,
    profile: Option<&str>,
    name: &str,
    value: EntryValue<'_>,
    notes: Option<&Notes>,
) -> Result<(), Failure> {
    let text = fs::read_to_string(file).map_err(Failure::Io)?;
    let updated = with_entry(&text, profile, name, value, notes)?;
    save(file, &updated)
}

fn save(file: &Path, text: &str) -> Result<(), Failure> {
    let tmp = file.with_extension("toml.tmp");
    fs::write(&tmp, text).map_err(Failure::Io)?;
    fs::rename(&tmp, file).map_err(Failure::Io)
}

// .env 끝의 주석은 env 표가 파일 맨 끝일 때만 붙인다. 아니면 다른 표 아래로 들어가 뜻이 바뀐다.
pub fn append_trailing_notes(file: &Path, profile: Option<&str>, notes: &str) -> Result<(), Failure> {
    let text = fs::read_to_string(file).map_err(Failure::Io)?;
    let header = profile.map_or_else(|| "[env]".to_owned(), |p| format!("[profiles.{p}.env]"));
    let last = text.lines().rev().find(|line| line.trim_start().starts_with('['));
    if last.map(str::trim) != Some(header.as_str()) {
        return Ok(());
    }
    let mut updated = text;
    if !updated.ends_with('\n') {
        updated.push('\n');
    }
    updated.push_str(notes);
    save(file, &updated)
}

// vault.toml [env]의 키 순서와 주석. .env로 내보낼 때 그대로 따른다.
#[derive(Debug, PartialEq, Eq)]
pub enum Layout {
    Raw(String),
    Key { name: String, comment: Option<String> },
}

pub fn env_layout(file: &Path, profile: Option<&str>) -> Result<Vec<Layout>, Failure> {
    let text = fs::read_to_string(file).map_err(Failure::Io)?;
    layout(&text, profile)
}

fn layout(text: &str, profile: Option<&str>) -> Result<Vec<Layout>, Failure> {
    let doc: DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| Failure::Usage(e.to_string()))?;
    let mut tables = vec![doc.get("env").and_then(Item::as_table)];
    if let Some(profile) = profile {
        tables.push(
            doc.get("profiles")
                .and_then(|p| p.get(profile))
                .and_then(|p| p.get("env"))
                .and_then(Item::as_table),
        );
    }
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for table in tables.into_iter().flatten() {
        for (name, item) in table {
            if !seen.insert(name.to_owned()) {
                continue;
            }
            let prefix = table
                .key(name)
                .and_then(|key| key.leaf_decor().prefix())
                .and_then(|raw| raw.as_str())
                .unwrap_or("");
            let mut segments: Vec<&str> = prefix.split('\n').collect();
            segments.pop();
            for segment in segments {
                let line = segment.trim();
                if line.is_empty() || line.starts_with('#') {
                    out.push(Layout::Raw(line.to_owned()));
                }
            }
            let comment = item
                .as_value()
                .and_then(|value| value.decor().suffix())
                .and_then(|raw| raw.as_str())
                .map(str::trim)
                .filter(|c| c.starts_with('#'))
                .map(str::to_owned);
            out.push(Layout::Key {
                name: name.to_owned(),
                comment,
            });
        }
    }
    let header = profile.map_or_else(|| "[env]".to_owned(), |p| format!("[profiles.{p}.env]"));
    let last = text.lines().rev().find(|line| line.trim_start().starts_with('['));
    if last.map(str::trim) == Some(header.as_str())
        && let Some(trailing) = doc.trailing().as_str()
    {
        out.extend(
            trailing
                .lines()
                .map(str::trim)
                .filter(|line| line.is_empty() || line.starts_with('#'))
                .map(|line| Layout::Raw(line.to_owned())),
        );
    }
    Ok(out)
}

fn with_entry(
    text: &str,
    profile: Option<&str>,
    name: &str,
    value: EntryValue<'_>,
    notes: Option<&Notes>,
) -> Result<String, Failure> {
    let (key, text_value, others, from) = match value {
        EntryValue::Reference(r) => ("ref", r, ["value", "sealed", "from"].as_slice(), None),
        EntryValue::Plain(v) => ("value", v, ["ref", "sealed", "from"].as_slice(), None),
        EntryValue::Sealed { armored, from } => {
            ("sealed", armored, ["ref", "value", "from"].as_slice(), from)
        }
    };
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
            for other in others {
                entry.remove(other);
            }
            entry.insert(key, text_value.into());
            if let Some(from) = from {
                entry.insert("from", from.into());
            }
            entry.fmt();
        }
        Some(Item::Table(entry)) => {
            for other in others {
                entry.remove(other);
            }
            entry.insert(key, toml_edit::value(text_value));
            if let Some(from) = from {
                entry.insert("from", toml_edit::value(from));
            }
        }
        _ => {
            let mut entry = InlineTable::new();
            entry.insert(key, text_value.into());
            if let Some(from) = from {
                entry.insert("from", from.into());
            }
            env.insert(name, Item::Value(entry.into()));
        }
    }
    if let Some(notes) = notes {
        if !notes.before.is_empty()
            && let Some(mut key) = env.key_mut(name)
        {
            key.leaf_decor_mut().set_prefix(notes.before.as_str());
        }
        if let Some(after) = &notes.after
            && let Some(value) = env.get_mut(name).and_then(Item::as_value_mut)
        {
            value.decor_mut().set_suffix(format!(" {after}"));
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
    use super::{EntryValue, Layout, Notes, layout, with_entry};

    #[test]
    fn adds_and_replaces_references_keeping_the_rest() {
        let text = "# folio\n[project]\nname = \"folio\"\n\n[env]\nPORT = { value = 3000, type = \"number\" } # local\nAPI = { value = \"x\", agent = \"proxy\" }\n";
        let added = with_entry(
            text,
            None,
            "DATABASE_URL",
            EntryValue::Reference("vault://personal/a/token"),
            None,
        )
        .unwrap_or_default();
        assert!(added.contains("# folio"));
        assert!(added.contains("PORT = { value = 3000, type = \"number\" } # local"));
        assert!(added.contains("DATABASE_URL = { ref = \"vault://personal/a/token\" }"));
        let replaced = with_entry(
            &added,
            None,
            "API",
            EntryValue::Reference("vault://personal/b/token"),
            None,
        )
        .unwrap_or_default();
        assert!(replaced.contains("API = { agent = \"proxy\", ref = \"vault://personal/b/token\" }"));
        let profiled = with_entry(
            text,
            Some("production"),
            "API",
            EntryValue::Reference("vault://personal/c/token"),
            None,
        )
        .unwrap_or_default();
        assert!(profiled.contains("[profiles.production.env]"));
        assert!(!profiled.contains("[profiles]\n"));
    }

    #[test]
    fn notes_land_around_the_entry_and_read_back_in_order() -> Result<(), crate::refs::Failure> {
        let mut text = "[project]\nname = \"x\"\n\n[env]\n".to_owned();
        let notes = [
            ("DB", "# Database\n", Some("# local")),
            ("PORT", "\n# OLD_TOKEN=\n", None),
        ];
        for (name, before, after) in notes {
            let notes = Notes {
                before: before.to_owned(),
                after: after.map(str::to_owned),
            };
            text = with_entry(&text, None, name, EntryValue::Plain("v"), Some(&notes))?;
        }
        assert!(text.contains("[env]\n# Database\nDB = { value = \"v\" } # local\n\n# OLD_TOKEN=\nPORT"));
        assert_eq!(
            layout(&text, None)?,
            vec![
                Layout::Raw("# Database".into()),
                Layout::Key {
                    name: "DB".into(),
                    comment: Some("# local".into())
                },
                Layout::Raw(String::new()),
                Layout::Raw("# OLD_TOKEN=".into()),
                Layout::Key {
                    name: "PORT".into(),
                    comment: None
                },
            ]
        );
        Ok(())
    }
}
