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

use crate::client::{self, Socket, Transport};
use crate::runtime::store::{Session, Want};
use crate::{output, project, runtime, sealed};

#[derive(Debug)]
pub enum Failure {
    Daemon,
    Response(Response),
    Usage(String),
    Io(io::Error),
}

impl Failure {
    pub fn message(&self) -> String {
        match self {
            Self::Daemon => "vaultd is not running".into(),
            Self::Response(Response::Ok(_)) => "unexpected reply".into(),
            Self::Response(Response::Error { message, .. } | Response::NeedsApproval { message, .. })
            | Self::Usage(message) => message.clone(),
            Self::Io(error) => error.to_string(),
        }
    }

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
    read_ref(transport, reference, false)
}

// 셸 훅용. 다시 확인할 칸은 승인 창을 띄우지 않고 Ok(None)으로 건너뛴다. 훅은 프롬프트를 띄우지 않는다.
pub fn resolve_without_prompt(
    transport: &mut impl Transport,
    reference: &str,
) -> Result<Option<Secret>, Failure> {
    match read_ref(transport, reference, true) {
        Err(Failure::Response(Response::Error { message, .. }))
            if message == vault_core::refs::read::ASKS_FIRST =>
        {
            Ok(None)
        }
        other => other.map(Some),
    }
}

fn read_ref(transport: &mut impl Transport, reference: &str, no_prompt: bool) -> Result<Secret, Failure> {
    let request = Request {
        op: "ref.read".into(),
        input: if no_prompt {
            json!({ "ref": reference, "no_prompt": true })
        } else {
            json!({ "ref": reference })
        },
        caller: client::caller(),
    };
    let reply = transport.send(&request).map_err(|_| Failure::Daemon)?;
    let out = match reply {
        Response::Ok(out) => out,
        // 사람이 부른 명령은 "볼 때 다시 확인" 칸의 승인을 기다렸다가 그 결과를 쓴다. 에이전트는 기다리지 않는다.
        Response::NeedsApproval { id: Some(id), .. } if request.caller == Caller::Human && !no_prompt => {
            wait_approved(transport, &id)?
        }
        other => return Err(Failure::Response(other)),
    };
    match out {
        Value::Object(mut out) => match out.remove("value") {
            Some(Value::String(value)) => Ok(Secret::new(Zeroizing::new(value).as_str())),
            _ => Err(Failure::Usage("vaultd returned no value".into())),
        },
        _ => Err(Failure::Usage("vaultd returned no value".into())),
    }
}

const APPROVAL_WAIT: std::time::Duration = std::time::Duration::from_secs(120);

fn wait_approved(transport: &mut impl Transport, id: &str) -> Result<Value, Failure> {
    let _ = writeln!(io::stderr(), "vault: approve on your Mac");
    let started = std::time::Instant::now();
    while started.elapsed() < APPROVAL_WAIT {
        let request = Request {
            op: "daemon.approval".into(),
            input: json!({ "id": id }),
            caller: Caller::Human,
        };
        let Response::Ok(answer) = transport.send(&request).map_err(|_| Failure::Daemon)? else {
            break;
        };
        match answer.get("status").and_then(Value::as_str) {
            Some("approved") => {
                return answer
                    .get("result")
                    .cloned()
                    .ok_or_else(|| Failure::Usage("the approved value was already read".into()));
            }
            Some("pending") => thread::sleep(std::time::Duration::from_millis(300)),
            _ => break,
        }
    }
    Err(Failure::Usage("not approved".into()))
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

#[derive(Debug, Default)]
pub struct Prepared {
    pub plain: BTreeMap<String, String>,
    pub secrets: BTreeMap<String, Secret>,
    pub session: Session,
}

fn want(name: &str, source: &Source<'_>) -> Option<Want> {
    match source {
        Source::Provider { provider, key } => Some(Want {
            env: name.to_owned(),
            provider: Some(((*provider).to_owned(), key.unwrap_or(name).to_owned())),
            lease: None,
        }),
        Source::Lease(lease) => Some(Want {
            env: name.to_owned(),
            provider: None,
            lease: Some((*lease).to_owned()),
        }),
        _ => None,
    }
}

fn runtime_failure(error: &runtime::RuntimeError) -> Failure {
    Failure::Usage(error.to_string())
}

fn names<'a>(wants: &'a [Want], what: fn(&'a Want) -> Option<&'a str>) -> Vec<&'a str> {
    wants.iter().filter_map(what).collect()
}

// provider·lease 설정의 vault:// 참조는 그 변수를 쓰는 실행에 딸린 것으로 데몬에 묻는다. 에이전트는 그 변수의 grant로 받는다.
fn config_entries(
    manifest: &vault_core::env::manifest::Manifest,
    wants: &[Want],
    policy: &BTreeMap<&str, Value>,
) -> Vec<Value> {
    let providers = names(wants, |w| w.provider.as_ref().map(|(p, _)| p.as_str()));
    let leases = names(wants, |w| w.lease.as_deref());
    let mut out: Vec<Value> = Vec::new();
    for config in runtime::configs(manifest, &providers, &leases) {
        let owner = wants
            .iter()
            .find(|w| {
                w.provider.as_ref().is_some_and(|(p, _)| p == config.name) && config.what == "provider"
                    || w.lease.as_deref() == Some(config.name) && config.what == "lease"
            })
            .map_or("", |w| w.env.as_str());
        for (slot, reference) in config.references() {
            out.push(json!({
                "name": slot,
                "ref": reference,
                "policy": policy.get(owner).cloned().unwrap_or_else(|| json!("exec")),
                "for": owner,
            }));
        }
    }
    out
}

impl Prepared {
    pub fn apply(&self, command: &mut Command) {
        for (name, value) in &self.plain {
            if !self.secrets.contains_key(name) {
                command.env(name, value);
            }
        }
        for (name, value) in &self.secrets {
            command.env(name, value.expose());
        }
    }

    pub fn masker(&self) -> Masker {
        Masker::new(self.secrets.values().map(Secret::expose))
    }
}

// vault.toml과 환경 변수의 참조를 값으로 바꾼다. 에이전트가 부르면 데몬이 grant 안의 것만 내준다.
pub fn prepare(
    transport: &mut impl Transport,
    caller: Caller,
    command_line: &[String],
    profile: Option<&str>,
    extra: &BTreeMap<String, String>,
) -> Result<Prepared, Failure> {
    let mut prepared = Prepared::default();
    let mut entries: Vec<Value> = Vec::new();
    let mut wants: Vec<Want> = Vec::new();
    let cwd = std::env::current_dir().map_err(Failure::Io)?;
    let found = project::find(&cwd)?;
    if let Some(found) = &found {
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
                    entries.push(json!({ "name": name, "ref": reference, "policy": entry.agent }));
                }
                Source::Value(value) => {
                    prepared.plain.insert(name.to_owned(), value);
                }
                Source::Sealed(armored) => {
                    entries.push(json!({ "name": name, "sealed": armored, "policy": entry.agent }));
                }
                source @ (Source::Provider { .. } | Source::Lease(_)) => {
                    wants.extend(want(name, &source));
                    entries.push(json!({ "name": name, "policy": entry.agent, "external": true }));
                }
                Source::Missing => {}
            }
        }
        let policy: BTreeMap<&str, Value> = entries
            .iter()
            .filter_map(|e| Some((e["name"].as_str()?, e["policy"].clone())))
            .collect();
        let config = config_entries(manifest, &wants, &policy);
        entries.extend(config);
    }
    for (name, reference) in std::env::vars().filter(|(_, value)| template::is_reference(value)) {
        entries.retain(|e| e["name"] != name.as_str());
        entries.push(json!({ "name": name, "ref": reference, "policy": "exec" }));
    }
    for (name, reference) in extra {
        entries.retain(|e| e["name"] != name.as_str());
        entries.push(json!({ "name": name, "ref": reference, "policy": "exec" }));
    }
    if entries.is_empty() {
        return Ok(prepared);
    }
    let request = Request {
        op: "daemon.use".into(),
        input: json!({
            "project": project::root(found.as_ref(), &cwd),
            "command": command_line.join(" "),
            "mode": "exec",
            "entries": entries,
        }),
        caller,
    };
    match transport.send(&request).map_err(|_| Failure::Daemon)? {
        Response::Ok(Value::Object(mut out)) => {
            if let Some(Value::Object(values)) = out.remove("values") {
                for (name, value) in values {
                    if let Value::String(value) = value {
                        let value = Zeroizing::new(value);
                        prepared.secrets.insert(name, Secret::new(value.as_str()));
                    }
                }
            }
        }
        other => return Err(Failure::Response(other)),
    }
    if let Some(found) = &found {
        open_session(&mut prepared, found, &cwd, &wants, command_line)?;
    }
    Ok(prepared)
}

fn open_session(
    prepared: &mut Prepared,
    found: &project::Project,
    cwd: &std::path::Path,
    wants: &[Want],
    command_line: &[String],
) -> Result<(), Failure> {
    if wants.is_empty() {
        return Ok(());
    }
    let slots: Vec<String> = prepared
        .secrets
        .keys()
        .filter(|k| k.starts_with("__vault."))
        .cloned()
        .collect();
    let filled: BTreeMap<String, Secret> = slots
        .into_iter()
        .filter_map(|k| prepared.secrets.remove(&k).map(|v| (k, v)))
        .collect();
    let root = project::root(Some(found), cwd);
    let (values, session) = Session::open(
        std::path::Path::new(&root),
        &found.manifest,
        wants,
        &filled,
        &command_line.join(" "),
    )
    .map_err(|e| runtime_failure(&e))?;
    prepared.secrets.extend(values);
    prepared.session = session;
    Ok(())
}

// 데몬 없이 sealed와 value만으로 실행한다. Linux, CI, Vault가 없는 팀원이 쓰는 길이다.
fn prepare_locally(
    identities: &[Box<dyn age::Identity>],
    profile: Option<&str>,
    command: &str,
) -> Result<Prepared, Failure> {
    let mut prepared = Prepared::default();
    let cwd = std::env::current_dir().map_err(Failure::Io)?;
    let Some(found) = project::find(&cwd)? else {
        return Ok(prepared);
    };
    let mut wants = Vec::new();
    for (name, entry) in found
        .manifest
        .env_for(profile)
        .map_err(|e| Failure::Usage(e.to_string()))?
    {
        match entry.source() {
            Source::Value(value) => {
                prepared.plain.insert(name.to_owned(), value);
            }
            Source::Sealed(armored) => {
                prepared
                    .secrets
                    .insert(name.to_owned(), sealed::open_local(identities, name, armored)?);
            }
            Source::Reference(_) if !entry.required => {}
            Source::Reference(_) => {
                return Err(Failure::Usage(format!(
                    "`{name}` lives in Vault and vaultd is not running here; seal it with `vault env seal {name}`"
                )));
            }
            source @ (Source::Provider { .. } | Source::Lease(_)) => wants.extend(want(name, &source)),
            Source::Missing => {}
        }
    }
    if !wants.is_empty() {
        let root = project::root(Some(&found), &cwd);
        let (values, session) = Session::open(
            std::path::Path::new(&root),
            &found.manifest,
            &wants,
            &BTreeMap::new(),
            command,
        )
        .map_err(|e| runtime_failure(&e))?;
        prepared.secrets.extend(values);
        prepared.session = session;
    }
    Ok(prepared)
}

pub fn run(command_line: &[String], mask: bool, profile: Option<&str>) -> Result<ExitCode, Failure> {
    run_with(command_line, mask, profile, &Extra::default())
}

// 셸 플러그인이 vault.toml 말고 더 넘기는 값. 파일은 값을 채운 임시 파일을 만들고 그 경로를 환경 변수로 준다.
#[derive(Debug, Default)]
pub struct Extra {
    pub env: BTreeMap<String, String>,
    pub files: Vec<ExtraFile>,
}

#[derive(Debug)]
pub struct ExtraFile {
    pub env: String,
    pub reference: String,
    pub base: Option<std::path::PathBuf>,
    pub template: String,
}

const FILE_SLOT: &str = "__VAULT_PLUGIN_FILE_";

pub fn run_with(
    command_line: &[String],
    mask: bool,
    profile: Option<&str>,
    extra: &Extra,
) -> Result<ExitCode, Failure> {
    let Some((program, args)) = command_line.split_first() else {
        return Err(Failure::Usage("vault run -- <command>".into()));
    };
    let caller = client::caller();
    // 에이전트는 가리기를 끌 수 없다.
    let mask = mask || matches!(caller, Caller::Agent { .. });
    let mut refs = extra.env.clone();
    for (index, file) in extra.files.iter().enumerate() {
        refs.insert(format!("{FILE_SLOT}{index}"), file.reference.clone());
    }
    let mut prepared = match Socket::from_env().and_then(|socket| socket.ping().map(|()| socket)) {
        Ok(mut socket) => prepare(&mut socket, caller, command_line, profile, &refs)?,
        Err(_) if refs.is_empty() => match sealed::local_identities()? {
            Some(identities) => prepare_locally(&identities, profile, &command_line.join(" "))?,
            None => return Err(Failure::Daemon),
        },
        Err(_) => return Err(Failure::Daemon),
    };
    let masker = Arc::new(if mask {
        prepared.masker()
    } else {
        Masker::default()
    });
    let mut command = Command::new(program);
    command.args(args);
    let mut temporary = Vec::new();
    for (index, file) in extra.files.iter().enumerate() {
        let Some(value) = prepared.secrets.remove(&format!("{FILE_SLOT}{index}")) else {
            continue;
        };
        let path = write_temporary(file, &value)?;
        command.env(&file.env, &path);
        temporary.push(path);
    }
    prepared.apply(&mut command);
    let mut session = std::mem::take(&mut prepared.session);
    drop(prepared);
    let code = spawn(command, &masker, &mut session);
    session.close();
    for path in temporary {
        let _ = fs::remove_file(path);
    }
    code
}

// 원래 설정 파일 내용을 앞에 두고 토큰 줄을 붙인다. 주인만 읽을 수 있게 만들고 실행이 끝나면 지운다.
fn write_temporary(file: &ExtraFile, value: &Secret) -> Result<std::path::PathBuf, Failure> {
    let mut content = Zeroizing::new(
        file.base
            .as_ref()
            .and_then(|base| fs::read_to_string(base).ok())
            .unwrap_or_default(),
    );
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    content.push_str(&file.template.replace("{value}", value.expose()));
    content.push('\n');
    let dir = std::env::temp_dir();
    for attempt in 0..16_u32 {
        let path = dir.join(format!("vault-plugin-{}-{attempt}", std::process::id()));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
        {
            Ok(mut handle) => {
                handle.write_all(content.as_bytes()).map_err(Failure::Io)?;
                return Ok(path);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(Failure::Io(error)),
        }
    }
    Err(Failure::Usage("could not create a temporary file".into()))
}

// lease가 있으면 vault가 먼저 죽지 않도록 신호를 받아 자식에게 넘기고, 자식이 끝난 뒤 회수한다.
fn forward_signals(child: u32) -> Option<signal_hook::iterator::Handle> {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
    let mut signals = signal_hook::iterator::Signals::new([SIGINT, SIGTERM, SIGHUP]).ok()?;
    let handle = signals.handle();
    let pid = nix::unistd::Pid::from_raw(i32::try_from(child).ok()?);
    thread::spawn(move || {
        for signal in signals.forever() {
            // Ctrl-C는 같은 프로세스 그룹의 자식도 이미 받았다.
            if signal != SIGINT
                && let Ok(signal) = nix::sys::signal::Signal::try_from(signal)
            {
                let _ = nix::sys::signal::kill(pid, signal);
            }
        }
    });
    Some(handle)
}

fn spawn(mut command: Command, masker: &Arc<Masker>, session: &mut Session) -> Result<ExitCode, Failure> {
    if masker.is_empty() {
        let mut child = command.spawn().map_err(Failure::Io)?;
        let signals = (!session.is_empty())
            .then(|| forward_signals(child.id()))
            .flatten();
        session.started(child.id());
        let status = child.wait().map_err(Failure::Io);
        if let Some(signals) = signals {
            signals.close();
        }
        return Ok(exit_code(status?.code()));
    }
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(Failure::Io)?;
    let signals = (!session.is_empty())
        .then(|| forward_signals(child.id()))
        .flatten();
    session.started(child.id());
    let pipes = [
        child
            .stdout
            .take()
            .map(|p| relay(p, io::stdout(), Arc::clone(masker))),
        child
            .stderr
            .take()
            .map(|p| relay(p, io::stderr(), Arc::clone(masker))),
    ];
    let status = child.wait().map_err(Failure::Io);
    if let Some(signals) = signals {
        signals.close();
    }
    for pipe in pipes.into_iter().flatten() {
        let _ = pipe.join();
    }
    Ok(exit_code(status?.code()))
}

pub struct Captured {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

const CAPTURE_LIMIT: usize = 64 * 1024;

// MCP `run`용. 출력은 가린 뒤에만 돌려주고, 너무 길면 뒤쪽만 남긴다.
pub fn capture(
    transport: &mut impl Transport,
    caller: Caller,
    command_line: &[String],
    profile: Option<&str>,
) -> Result<Captured, Failure> {
    let Some((program, args)) = command_line.split_first() else {
        return Err(Failure::Usage("run needs a command".into()));
    };
    let mut prepared = prepare(transport, caller, command_line, profile, &BTreeMap::new())?;
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    prepared.apply(&mut command);
    let masker = prepared.masker();
    let mut session = std::mem::take(&mut prepared.session);
    drop(prepared);
    let output = command.spawn().and_then(|child| {
        session.started(child.id());
        child.wait_with_output()
    });
    session.close();
    let output = output.map_err(Failure::Io)?;
    let tail = |bytes: &[u8]| {
        let text = masker.mask(&String::from_utf8_lossy(bytes));
        let cut = text.len().saturating_sub(CAPTURE_LIMIT);
        let cut = (cut..text.len())
            .find(|i| text.is_char_boundary(*i))
            .unwrap_or(text.len());
        text[cut..].to_owned()
    };
    Ok(Captured {
        code: output.status.code(),
        stdout: tail(&output.stdout),
        stderr: tail(&output.stderr),
    })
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
