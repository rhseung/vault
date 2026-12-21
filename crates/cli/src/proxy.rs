use std::fs;
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use serde_json::{Value, json};
use vault_core::env::manifest::Source;
use vault_core::proxy::sandbox;

use crate::client::Socket;
use crate::project;
use crate::refs::Failure;

const SYSTEM_BUNDLES: &[&str] = &[
    "/etc/ssl/cert.pem",
    "/etc/ssl/certs/ca-certificates.crt",
    "/etc/pki/tls/certs/ca-bundle.crt",
];

// 도구마다 프록시와 CA를 읽는 변수가 다르다. 하나라도 빠지면 그 도구는 프록시를 건너뛰거나 인증서를 거부한다.
pub fn vars(port: u16, token: &str, ca: &Path, bundle: &Path) -> Vec<(&'static str, String)> {
    let url = format!("http://vault:{token}@127.0.0.1:{port}");
    let ca = ca.display().to_string();
    let bundle = bundle.display().to_string();
    vec![
        ("HTTPS_PROXY", url.clone()),
        ("https_proxy", url.clone()),
        ("HTTP_PROXY", url.clone()),
        ("http_proxy", url.clone()),
        ("ALL_PROXY", url),
        ("NO_PROXY", "localhost,127.0.0.1,::1".into()),
        ("no_proxy", "localhost,127.0.0.1,::1".into()),
        ("NODE_USE_ENV_PROXY", "1".into()),
        ("NODE_EXTRA_CA_CERTS", ca),
        ("SSL_CERT_FILE", bundle.clone()),
        ("REQUESTS_CA_BUNDLE", bundle.clone()),
        ("CURL_CA_BUNDLE", bundle.clone()),
        ("GIT_SSL_CAINFO", bundle.clone()),
        ("DENO_CERT", bundle),
    ]
}

pub fn bundle(system: Option<&str>, ca: &str) -> String {
    let mut out = system.unwrap_or_default().trim_end().to_owned();
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(ca.trim_end());
    out.push('\n');
    out
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write_private(path: &Path, text: &str) -> Result<(), Failure> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(Failure::Io)?;
    file.write_all(text.as_bytes()).map_err(Failure::Io)
}

pub fn run(command_line: &[String], use_sandbox: bool, profile: Option<&str>) -> Result<ExitCode, Failure> {
    let Some((program, args)) = command_line.split_first() else {
        return Err(Failure::Usage("vault proxy run -- <command>".into()));
    };
    if use_sandbox && !Path::new("/usr/bin/sandbox-exec").exists() {
        return Err(Failure::Usage("--sandbox needs macOS sandbox-exec".into()));
    }
    let cwd = std::env::current_dir().map_err(Failure::Io)?;
    let found = project::find(&cwd)?.ok_or_else(|| Failure::Usage("no vault.toml here or above".into()))?;
    let manifest = &found.manifest;
    if manifest.proxy.rules.is_empty() {
        return Err(Failure::Usage(format!(
            "{} has no [proxy.rules]",
            found.file.display()
        )));
    }
    let env = manifest
        .env_for(profile)
        .map_err(|e| Failure::Usage(e.to_string()))?;
    let mut plain = Vec::new();
    let mut entries = Vec::new();
    for (name, entry) in &env {
        match entry.source() {
            Source::Value(value) if entry.shell => plain.push(((*name).to_owned(), value)),
            Source::Reference(reference) => {
                entries.push(json!({ "name": name, "ref": reference, "policy": entry.agent }));
            }
            Source::Sealed(armored) => {
                entries.push(json!({ "name": name, "sealed": armored, "policy": entry.agent }));
            }
            _ => {}
        }
    }
    let mut socket = Socket::from_env().map_err(|_| Failure::Daemon)?;
    let started = project::call(
        &mut socket,
        "daemon.proxy.start",
        json!({
            "project": project::root(Some(&found), &cwd),
            "command": command_line.join(" "),
            "entries": entries,
            "proxy": manifest.proxy,
        }),
    )?;
    let token = started["token"].as_str().unwrap_or_default().to_owned();
    let port = started["port"]
        .as_u64()
        .and_then(|p| u16::try_from(p).ok())
        .ok_or_else(|| Failure::Usage("vaultd returned no proxy port".into()))?;
    let ca = started["ca"].as_str().unwrap_or_default();

    let dir = std::env::temp_dir().join(format!("vault-proxy-{}", &token[..token.len().min(12)]));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .map_err(Failure::Io)?;
    let scratch = Scratch(dir);
    let ca_file = scratch.0.join("ca.pem");
    let bundle_file = scratch.0.join("bundle.pem");
    write_private(&ca_file, ca)?;
    let system = SYSTEM_BUNDLES.iter().find_map(|p| fs::read_to_string(p).ok());
    write_private(&bundle_file, &bundle(system.as_deref(), ca))?;

    let mut command = if use_sandbox {
        let home = std::env::var("HOME").unwrap_or_default();
        let mut command = Command::new("/usr/bin/sandbox-exec");
        command
            .arg("-p")
            .arg(sandbox::profile(&home, &[]))
            .arg(program)
            .args(args);
        command
    } else {
        let mut command = Command::new(program);
        command.args(args);
        command
    };
    command.envs(plain);
    if let Some(Value::Object(fakes)) = started.get("fakes") {
        for (name, fake) in fakes {
            if let Some(fake) = fake.as_str() {
                command.env(name, fake);
            }
        }
    }
    command.envs(vars(port, &token, &ca_file, &bundle_file));
    let status = command.status();
    let _ = project::call(&mut socket, "daemon.proxy.stop", json!({ "token": token }));
    drop(scratch);
    let status = status.map_err(Failure::Io)?;
    Ok(ExitCode::from(
        status.code().and_then(|c| u8::try_from(c).ok()).unwrap_or(1),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_every_tool_at_the_proxy_and_ca() {
        let vars = vars(
            4242,
            "abc",
            Path::new("/tmp/x/ca.pem"),
            Path::new("/tmp/x/bundle.pem"),
        );
        let get = |k: &str| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("HTTPS_PROXY"), Some("http://vault:abc@127.0.0.1:4242"));
        assert_eq!(get("NODE_EXTRA_CA_CERTS"), Some("/tmp/x/ca.pem"));
        assert_eq!(get("SSL_CERT_FILE"), Some("/tmp/x/bundle.pem"));
        assert_eq!(get("NO_PROXY"), Some("localhost,127.0.0.1,::1"));
    }

    #[test]
    fn bundle_appends_the_proxy_ca() {
        assert_eq!(bundle(Some("SYS\n\n"), "CA\n"), "SYS\nCA\n");
        assert_eq!(bundle(None, "CA"), "CA\n");
    }
}
