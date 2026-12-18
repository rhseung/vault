use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::process::{Command, ExitCode, Stdio};
use std::sync::Arc;
use std::thread;

use serde_json::{Value, json};
use vault_core::env::manifest::Source;
use vault_core::model::Secret;
use vault_core::refs::mask::Masker;
use vault_core::refs::template;
use vault_core::registry::Caller;
use vault_core::wire::{Request, Response};
use zeroize::Zeroizing;

use crate::client::{Socket, Transport};
use crate::{output, project};

#[derive(Debug)]
pub enum Failure {
    Daemon,
    Response(Response),
    Usage(String),
    Io(io::Error),
}

impl Failure {
    pub fn exit(self) -> ExitCode {
        match self {
            Self::Daemon => output::fail("daemon_unavailable", "vaultd is not running", 1),
            Self::Response(response) => output::response(response),
            Self::Usage(message) => output::fail("usage", &message, 2),
            Self::Io(error) => output::fail("io", &error.to_string(), 1),
        }
    }
}

pub fn resolve(transport: &mut impl Transport, reference: &str) -> Result<Secret, Failure> {
    let request = Request {
        op: "ref.read".into(),
        input: json!({ "ref": reference }),
        caller: Caller::Human,
    };
    match transport.send(&request).map_err(|_| Failure::Daemon)? {
        Response::Ok(Value::Object(mut out)) => match out.remove("value") {
            Some(Value::String(value)) => Ok(Secret::new(Zeroizing::new(value).as_str())),
            _ => Err(Failure::Usage("vaultd returned no value".into())),
        },
        other => Err(Failure::Response(other)),
    }
}

pub fn read(reference: &str, json: bool, newline: bool) -> Result<ExitCode, Failure> {
    let mut socket = Socket::from_env().map_err(|_| Failure::Daemon)?;
    let value = resolve(&mut socket, reference)?;
    if json {
        return Ok(output::print(
            &json!({ "ref": reference, "value": value.expose() }),
        ));
    }
    let mut out = io::stdout().lock();
    out.write_all(value.expose().as_bytes()).map_err(Failure::Io)?;
    if newline {
        out.write_all(b"\n").map_err(Failure::Io)?;
    }
    Ok(ExitCode::SUCCESS)
}

pub fn inject(input: Option<&str>, out: Option<&str>) -> Result<ExitCode, Failure> {
    let mut text = Zeroizing::new(String::new());
    match input {
        Some(path) => *text = fs::read_to_string(path).map_err(Failure::Io)?,
        None => {
            io::stdin().read_to_string(&mut text).map_err(Failure::Io)?;
        }
    }
    let slots = template::slots(&text).map_err(|e| Failure::Usage(e.to_string()))?;
    let mut socket = Socket::from_env().map_err(|_| Failure::Daemon)?;
    let values = slots
        .iter()
        .map(|slot| resolve(&mut socket, &slot.address.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    let filled = Zeroizing::new(template::fill(
        &text,
        &slots,
        &values.iter().map(Secret::expose).collect::<Vec<_>>(),
    ));
    match out {
        // 채운 파일에는 시크릿이 평문으로 들어가므로 주인만 읽게 만든다.
        Some(path) => OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
            .and_then(|mut file| file.write_all(filled.as_bytes()))
            .map_err(Failure::Io)?,
        None => io::stdout().write_all(filled.as_bytes()).map_err(Failure::Io)?,
    }
    Ok(ExitCode::SUCCESS)
}

pub fn run(command_line: &[String], mask: bool, profile: Option<&str>) -> Result<ExitCode, Failure> {
    let Some((program, args)) = command_line.split_first() else {
        return Err(Failure::Usage("vault run -- <command>".into()));
    };
    let mut plain: BTreeMap<String, String> = BTreeMap::new();
    let mut references: BTreeMap<String, String> = BTreeMap::new();
    let cwd = std::env::current_dir().map_err(Failure::Io)?;
    if let Some(found) = project::find(&cwd)? {
        let manifest = &found.manifest;
        let missing = manifest
            .missing(profile)
            .map_err(|e| Failure::Usage(e.to_string()))?;
        if !missing.is_empty() {
            return Err(Failure::Usage(format!(
                "{} has no value for {}; add one with vault set",
                found.file.display(),
                missing.join(", ")
            )));
        }
        for (name, entry) in manifest
            .env_for(profile)
            .map_err(|e| Failure::Usage(e.to_string()))?
        {
            match entry.source() {
                Source::Reference(reference) => {
                    references.insert(name.to_owned(), reference.to_owned());
                }
                Source::Value(value) => {
                    plain.insert(name.to_owned(), value);
                }
                Source::Sealed(_) => {
                    return Err(Failure::Usage(format!(
                        "`{name}` is sealed for teammates; sealed values are read with the team keys (vault env seal)"
                    )));
                }
                Source::Missing => {}
            }
        }
    }
    references.extend(std::env::vars().filter(|(_, value)| template::is_reference(value)));
    let mut env = BTreeMap::new();
    if !references.is_empty() {
        let mut socket = Socket::from_env().map_err(|_| Failure::Daemon)?;
        for (name, reference) in &references {
            env.insert(name.clone(), resolve(&mut socket, reference)?);
        }
    }
    let mut command = Command::new(program);
    command.args(args);
    for (name, value) in &plain {
        if !env.contains_key(name) {
            command.env(name, value);
        }
    }
    for (name, value) in &env {
        command.env(name, value.expose());
    }
    let masker = Arc::new(if mask {
        Masker::new(env.values().map(Secret::expose))
    } else {
        Masker::default()
    });
    drop(env);
    if masker.is_empty() {
        let status = command.status().map_err(Failure::Io)?;
        return Ok(exit_code(status.code()));
    }
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(Failure::Io)?;
    let pipes = [
        child
            .stdout
            .take()
            .map(|p| relay(p, io::stdout(), Arc::clone(&masker))),
        child
            .stderr
            .take()
            .map(|p| relay(p, io::stderr(), Arc::clone(&masker))),
    ];
    let status = child.wait().map_err(Failure::Io)?;
    for pipe in pipes.into_iter().flatten() {
        let _ = pipe.join();
    }
    Ok(exit_code(status.code()))
}

fn relay(
    from: impl Read + Send + 'static,
    mut to: impl Write + Send + 'static,
    masker: Arc<Masker>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut reader = BufReader::new(from);
        let mut line = Vec::new();
        while reader.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
            let text = String::from_utf8_lossy(&line);
            if to
                .write_all(masker.mask(&text).as_bytes())
                .and_then(|()| to.flush())
                .is_err()
            {
                break;
            }
            line.clear();
        }
    })
}

fn exit_code(code: Option<i32>) -> ExitCode {
    ExitCode::from(code.and_then(|c| u8::try_from(c).ok()).unwrap_or(1))
}
