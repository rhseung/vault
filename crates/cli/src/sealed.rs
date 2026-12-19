use std::collections::BTreeMap;
use std::fs;
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::process::ExitCode;
use std::str::FromStr as _;

use age::armor::{ArmoredReader, ArmoredWriter, Format};
use serde_json::{Value, json};
use toml_edit::{DocumentMut, Item, Table};
use vault_core::env::manifest::{Entry, Manifest, Source};
use vault_core::model::Secret;
use zeroize::Zeroizing;

use crate::client::Socket;
use crate::output;
use crate::project::{self, EntryValue, Project};
use crate::refs::Failure;

pub const IDENTITY_VAR: &str = "VAULT_AGE_IDENTITY";
pub const IDENTITY_FILE_VAR: &str = "VAULT_AGE_IDENTITY_FILE";

fn usage(message: impl Into<String>) -> Failure {
    Failure::Usage(message.into())
}

// 팀원 대부분이 가진 SSH 키와 기존 age 키를 받으려면 고전 수신자가 필요하다.
#[allow(deprecated)]
pub fn parse_recipient(text: &str) -> Result<Box<dyn age::Recipient + Send>, Failure> {
    let text = text.trim();
    if text.starts_with("age1pq") {
        return age::pq::Recipient::from_str(text)
            .map(|r| Box::new(r) as Box<dyn age::Recipient + Send>)
            .map_err(|e| usage(format!("bad age recipient: {e}")));
    }
    if text.starts_with("age1") {
        return age::x25519::Recipient::from_str(text)
            .map(|r| Box::new(r) as Box<dyn age::Recipient + Send>)
            .map_err(|e| usage(format!("bad age recipient: {e}")));
    }
    age::ssh::Recipient::from_str(text)
        .map(|r| Box::new(r) as Box<dyn age::Recipient + Send>)
        .map_err(|_| usage("a recipient is an age1... key or an ssh-ed25519 / ssh-rsa public key"))
}

pub fn seal(recipients: &BTreeMap<String, String>, value: &str) -> Result<String, Failure> {
    if recipients.is_empty() {
        return Err(usage(
            "[recipients] is empty; add one with `vault env recipients add`",
        ));
    }
    let parsed = recipients
        .values()
        .map(|r| parse_recipient(r))
        .collect::<Result<Vec<_>, _>>()?;
    let encryptor = age::Encryptor::with_recipients(parsed.iter().map(|r| r.as_ref() as &dyn age::Recipient))
        .map_err(|e| usage(e.to_string()))?;
    let mut out = Vec::new();
    let armored = ArmoredWriter::wrap_output(&mut out, Format::AsciiArmor).map_err(Failure::Io)?;
    let mut writer = encryptor.wrap_output(armored).map_err(Failure::Io)?;
    writer.write_all(value.as_bytes()).map_err(Failure::Io)?;
    writer
        .finish()
        .and_then(ArmoredWriter::finish)
        .map_err(Failure::Io)?;
    String::from_utf8(out).map_err(|_| usage("age produced non-text armor"))
}

// 데몬이 없는 곳(Linux, CI, Vault가 없는 팀원)에서는 환경 변수로 받은 age·SSH 개인키로 직접 푼다.
pub fn local_identities() -> Result<Option<Vec<Box<dyn age::Identity>>>, Failure> {
    let (buffer, name) = if let Ok(key) = std::env::var(IDENTITY_VAR) {
        (Zeroizing::new(key), IDENTITY_VAR.to_owned())
    } else if let Some(path) = std::env::var_os(IDENTITY_FILE_VAR) {
        let text = fs::read_to_string(&path).map_err(Failure::Io)?;
        (Zeroizing::new(text), Path::new(&path).display().to_string())
    } else {
        return Ok(None);
    };
    if buffer.contains("PRIVATE KEY-----") {
        let identity = age::ssh::Identity::from_buffer(buffer.as_bytes(), Some(name)).map_err(Failure::Io)?;
        return match identity {
            age::ssh::Identity::Unencrypted(_) => Ok(Some(vec![Box::new(identity)])),
            age::ssh::Identity::Encrypted(_) => Err(usage(
                "the SSH key has a passphrase; decrypt it into an age identity for CI",
            )),
            age::ssh::Identity::Unsupported(_) => Err(usage("this SSH key type is not supported by age")),
        };
    }
    let file = age::IdentityFile::from_buffer(buffer.as_bytes()).map_err(Failure::Io)?;
    let identities = file.into_identities().map_err(|e| usage(e.to_string()))?;
    Ok(Some(
        identities
            .into_iter()
            .map(|i| i as Box<dyn age::Identity>)
            .collect(),
    ))
}

pub fn open_local(
    identities: &[Box<dyn age::Identity>],
    name: &str,
    armored: &str,
) -> Result<Secret, Failure> {
    let fail = || usage(format!("`{name}` is not sealed to this key"));
    let decryptor =
        age::Decryptor::new_buffered(ArmoredReader::new(armored.as_bytes())).map_err(|_| fail())?;
    let mut reader = decryptor
        .decrypt(identities.iter().map(AsRef::as_ref))
        .map_err(|_| fail())?;
    let mut plain = Zeroizing::new(Vec::new());
    reader.read_to_end(&mut plain).map_err(Failure::Io)?;
    let text = Zeroizing::new(String::from_utf8(plain.to_vec()).map_err(|_| fail())?);
    Ok(Secret::new(text.as_str()))
}

pub fn fetch(
    socket: &mut Socket,
    project_root: &str,
    entries: &[Value],
) -> Result<BTreeMap<String, Secret>, Failure> {
    if entries.is_empty() {
        return Ok(BTreeMap::new());
    }
    let out = project::call(
        socket,
        "daemon.use",
        json!({ "project": project_root, "mode": "exec", "entries": entries }),
    )?;
    let mut values = BTreeMap::new();
    if let Some(Value::Object(map)) = out.get("values") {
        for (name, value) in map {
            if let Value::String(value) = value {
                values.insert(name.clone(), Secret::new(Zeroizing::new(value.clone()).as_str()));
            }
        }
    }
    Ok(values)
}

pub fn open_via_daemon(
    socket: &mut Socket,
    project_root: &str,
    name: &str,
    armored: &str,
) -> Result<Secret, Failure> {
    let mut values = fetch(
        socket,
        project_root,
        &[json!({ "name": name, "sealed": armored, "policy": "read" })],
    )?;
    values
        .remove(name)
        .ok_or_else(|| usage(format!("vaultd returned no value for `{name}`")))
}

fn here() -> Result<(Project, String), Failure> {
    let cwd = std::env::current_dir().map_err(Failure::Io)?;
    let found = project::find(&cwd)?.ok_or_else(|| usage("no vault.toml here; run `vault env init`"))?;
    let root = project::root(Some(&found), &cwd);
    Ok((found, root))
}

fn source_of(entry: &Entry) -> Option<Value> {
    match (entry.source(), &entry.from) {
        (_, Some(from)) => Some(json!({ "ref": from })),
        (Source::Reference(reference), None) => Some(json!({ "ref": reference })),
        (Source::Sealed(armored), None) => Some(json!({ "sealed": armored })),
        _ => None,
    }
}

// (프로필, 이름, 원본) 목록. 프로필 None은 기본 [env]다.
fn sealed_entries(manifest: &Manifest) -> Vec<(Option<String>, String, Value)> {
    let base = manifest.env.iter().map(|(k, e)| (None, k, e));
    let profiles = manifest
        .profiles
        .iter()
        .flat_map(|(p, profile)| profile.env.iter().map(move |(k, e)| (Some(p.clone()), k, e)));
    base.chain(profiles)
        .filter(|(_, _, e)| e.sealed.is_some())
        .filter_map(|(p, k, e)| Some((p, k.clone(), source_of(e)?)))
        .collect()
}

fn write_sealed(
    socket: &mut Socket,
    found: &Project,
    root: &str,
    targets: Vec<(Option<String>, String, Value)>,
) -> Result<Vec<String>, Failure> {
    let manifest = project::read_manifest(&found.file)?;
    let mut done = Vec::new();
    for (profile, name, mut source) in targets {
        source["name"] = json!(name);
        source["policy"] = json!("read");
        let from = source.get("ref").and_then(Value::as_str).map(str::to_owned);
        let value = fetch(socket, root, &[source])?
            .remove(&name)
            .ok_or_else(|| usage(format!("vaultd returned no value for `{name}`")))?;
        let armored = seal(&manifest.recipients, value.expose())?;
        project::write_entry(
            &found.file,
            profile.as_deref(),
            &name,
            EntryValue::Sealed {
                armored: &armored,
                from: from.as_deref(),
            },
        )?;
        done.push(match profile {
            Some(p) => format!("{p}.{name}"),
            None => name,
        });
    }
    Ok(done)
}

pub fn seal_command(names: &[String], all: bool, profile: Option<&str>) -> Result<ExitCode, Failure> {
    let (found, root) = here()?;
    let manifest = project::read_manifest(&found.file)?;
    let env = manifest.env_for(profile).map_err(|e| usage(e.to_string()))?;
    let wanted: Vec<&str> = if all {
        env.iter()
            .filter(|(_, e)| matches!(e.source(), Source::Reference(_)))
            .map(|(k, _)| *k)
            .collect()
    } else {
        names.iter().map(String::as_str).collect()
    };
    if wanted.is_empty() {
        return Err(usage("name the keys to seal, or pass --all"));
    }
    let mut targets = Vec::new();
    for name in wanted {
        let entry = env
            .get(name)
            .ok_or_else(|| usage(format!("no `{name}` in vault.toml")))?;
        let source =
            source_of(entry).ok_or_else(|| usage(format!("`{name}` has no value in Vault to seal")))?;
        let scope = profile
            .filter(|p| {
                manifest
                    .profiles
                    .get(*p)
                    .is_some_and(|pr| pr.env.contains_key(name))
            })
            .map(str::to_owned);
        targets.push((scope, name.to_owned(), source));
    }
    let mut socket = Socket::from_env().map_err(|_| Failure::Daemon)?;
    let sealed = write_sealed(&mut socket, &found, &root, targets)?;
    Ok(output::print(
        &json!({ "sealed": sealed, "recipients": manifest.recipients.keys().collect::<Vec<_>>() }),
    ))
}

pub fn reseal() -> Result<ExitCode, Failure> {
    let (found, root) = here()?;
    let manifest = project::read_manifest(&found.file)?;
    let targets = sealed_entries(&manifest);
    let mut socket = Socket::from_env().map_err(|_| Failure::Daemon)?;
    let sealed = write_sealed(&mut socket, &found, &root, targets)?;
    Ok(output::print(&json!({ "resealed": sealed })))
}

fn github_keys(user: &str) -> Result<String, Failure> {
    if user.is_empty() || !user.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(usage("not a GitHub user name"));
    }
    let body = ureq::get(&format!("https://github.com/{user}.keys"))
        .call()
        .map_err(|e| usage(format!("could not read {user}'s keys from GitHub: {e}")))?
        .body_mut()
        .read_to_string()
        .map_err(|e| usage(e.to_string()))?;
    let lines: Vec<&str> = body.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    lines
        .iter()
        .find(|l| l.starts_with("ssh-ed25519 "))
        .or_else(|| lines.iter().find(|l| l.starts_with("ssh-rsa ")))
        .map(|l| (*l).to_owned())
        .ok_or_else(|| usage(format!("{user} has no ssh-ed25519 or ssh-rsa key on GitHub")))
}

fn edit_recipients(file: &Path, edit: impl FnOnce(&mut Table)) -> Result<(), Failure> {
    let text = fs::read_to_string(file).map_err(Failure::Io)?;
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| usage(e.to_string()))?;
    let item = doc
        .as_table_mut()
        .entry("recipients")
        .or_insert_with(|| Item::Table(Table::new()));
    let table = item
        .as_table_mut()
        .ok_or_else(|| usage("[recipients] in vault.toml is not a table"))?;
    edit(table);
    let tmp = file.with_extension("toml.tmp");
    fs::write(&tmp, doc.to_string()).map_err(Failure::Io)?;
    fs::rename(&tmp, file).map_err(Failure::Io)
}

#[derive(Debug, Default)]
pub struct AddOptions<'a> {
    pub name: &'a str,
    pub key: Option<&'a str>,
    pub github: Option<&'a str>,
}

pub fn recipients_add(options: &AddOptions<'_>) -> Result<ExitCode, Failure> {
    let (found, root) = here()?;
    let mut socket = None;
    let key = match (options.key, options.github) {
        (Some(key), _) => key.trim().to_owned(),
        (None, Some(user)) => github_keys(user)?,
        (None, None) if options.name == "me" => {
            let socket = socket.insert(Socket::from_env().map_err(|_| Failure::Daemon)?);
            let out = project::call(socket, "daemon.age.identity", json!({}))?;
            out.get("recipient")
                .and_then(Value::as_str)
                .ok_or_else(|| usage("vaultd returned no age key"))?
                .to_owned()
        }
        (None, None) => github_keys(options.name)?,
    };
    parse_recipient(&key)?;
    edit_recipients(&found.file, |table| {
        table.insert(options.name, toml_edit::value(key.as_str()));
    })?;
    let manifest = project::read_manifest(&found.file)?;
    let targets = sealed_entries(&manifest);
    let resealed = if targets.is_empty() {
        Vec::new()
    } else {
        let socket = match &mut socket {
            Some(socket) => socket,
            None => socket.insert(Socket::from_env().map_err(|_| Failure::Daemon)?),
        };
        write_sealed(socket, &found, &root, targets)?
    };
    Ok(output::print(
        &json!({ "added": options.name, "recipient": key, "resealed": resealed }),
    ))
}

pub fn recipients_rm(name: &str) -> Result<ExitCode, Failure> {
    let (found, root) = here()?;
    let manifest = project::read_manifest(&found.file)?;
    if !manifest.recipients.contains_key(name) {
        return Err(usage(format!("no recipient `{name}`")));
    }
    edit_recipients(&found.file, |table| {
        table.remove(name);
    })?;
    let manifest = project::read_manifest(&found.file)?;
    let targets = sealed_entries(&manifest);
    // 빠진 사람이 이미 본 값은 다시 암호화해도 그 사람 손에 남는다. 원본을 바꿔야 한다.
    let rotate: Vec<String> = targets
        .iter()
        .map(|(p, k, _)| p.as_ref().map_or_else(|| k.clone(), |p| format!("{p}.{k}")))
        .collect();
    let resealed = if targets.is_empty() || manifest.recipients.is_empty() {
        Vec::new()
    } else {
        let mut socket = Socket::from_env().map_err(|_| Failure::Daemon)?;
        write_sealed(&mut socket, &found, &root, targets)?
    };
    Ok(output::print(
        &json!({ "removed": name, "resealed": resealed, "rotate": rotate }),
    ))
}

pub fn recipients_ls() -> Result<ExitCode, Failure> {
    let (found, _) = here()?;
    let manifest = project::read_manifest(&found.file)?;
    Ok(output::print(&json!({ "recipients": manifest.recipients })))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{open_local, parse_recipient, seal};

    #[test]
    #[allow(deprecated)]
    fn round_trips_through_age() {
        let identity = age::x25519::Identity::generate();
        let recipients = BTreeMap::from([("me".to_owned(), identity.to_public().to_string())]);
        let armored = seal(&recipients, "sk_test_123").unwrap_or_default();
        assert!(armored.starts_with("-----BEGIN AGE ENCRYPTED FILE-----"));
        assert!(!armored.contains("sk_test_123"));
        let identities: Vec<Box<dyn age::Identity>> = vec![Box::new(identity)];
        let opened = open_local(&identities, "KEY", &armored).map(|s| s.expose().to_owned());
        assert_eq!(opened.ok().as_deref(), Some("sk_test_123"));
        let other: Vec<Box<dyn age::Identity>> = vec![Box::new(age::x25519::Identity::generate())];
        assert!(open_local(&other, "KEY", &armored).is_err());
    }

    #[test]
    fn accepts_age_and_ssh_recipients() {
        assert!(
            parse_recipient(
                "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIHsKLqeplhpW+uObz5dvMgjz1OxfM/XXUB+VHtZ6isGN me"
            )
            .is_ok()
        );
        assert!(parse_recipient("not a key").is_err());
        assert!(seal(&BTreeMap::new(), "x").is_err());
    }
}
