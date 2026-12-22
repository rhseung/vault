use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::{self, IsTerminal as _, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{Value, json};
use vault_core::env::dotenv;
use vault_core::env::manifest::{self, Entry, Manifest, Source};
use vault_core::env::shell::{self, Shell, Verbosity};
use vault_core::model::Secret;
use zeroize::Zeroizing;

use crate::client::Socket;
use crate::output;
use crate::project::{self, EntryValue, Project};
use crate::refs::{Failure, resolve, resolve_without_prompt};

fn cwd() -> Result<PathBuf, Failure> {
    std::env::current_dir().map_err(Failure::Io)
}

fn require(start: &Path) -> Result<Project, Failure> {
    project::find(start)?
        .ok_or_else(|| Failure::Usage(format!("no {} here or above; run vault env init", manifest::FILE)))
}

pub fn init() -> Result<ExitCode, Failure> {
    let file = create_manifest(&cwd()?)?;
    Ok(output::print(&json!({ "created": file })))
}

fn create_manifest(dir: &Path) -> Result<PathBuf, Failure> {
    let file = dir.join(manifest::FILE);
    if file.exists() {
        return Err(Failure::Usage(format!("{} already exists", file.display())));
    }
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("project");
    let text = format!("[project]\nname = {}\n\n[env]\n", toml_string(name));
    fs::write(&file, text).map_err(Failure::Io)?;
    ignore(dir, &[manifest::LOCAL_FILE])?;
    Ok(file)
}

fn toml_string(text: &str) -> String {
    toml_edit::Value::from(text).to_string().trim().to_owned()
}

fn ignore(dir: &Path, patterns: &[&str]) -> Result<(), Failure> {
    let file = dir.join(".gitignore");
    let existing = fs::read_to_string(&file).unwrap_or_default();
    let missing: Vec<&&str> = patterns
        .iter()
        .filter(|p| !existing.lines().any(|line| line.trim() == **p))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    let mut out = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)
        .map_err(Failure::Io)?;
    if !existing.is_empty() && !existing.ends_with('\n') {
        out.write_all(b"\n").map_err(Failure::Io)?;
    }
    for pattern in missing {
        writeln!(out, "{pattern}").map_err(Failure::Io)?;
    }
    Ok(())
}

pub struct ImportOptions<'a> {
    pub file: &'a str,
    pub profile: Option<&'a str>,
    pub keep: bool,
}

// 값은 Vault로 옮기고 vault.toml에는 참조만 남긴다. 다 옮긴 뒤에야 원본을 지운다.
pub fn import(options: &ImportOptions<'_>) -> Result<ExitCode, Failure> {
    let dir = cwd()?;
    if project::find(&dir)?.is_none() {
        create_manifest(&dir)?;
    }
    let project = require(&dir)?;
    let source = dir.join(options.file);
    let text = Zeroizing::new(fs::read_to_string(&source).map_err(Failure::Io)?);
    let lines =
        dotenv::parse_lines(&text).map_err(|e| Failure::Usage(format!("{}: {e}", source.display())))?;
    let existing = project
        .manifest
        .env_for(options.profile)
        .map_err(|e| Failure::Usage(e.to_string()))?;
    let mut socket = None;
    let mut imported = Vec::new();
    let mut skipped = Vec::new();
    // 주석과 빈 줄은 다음에 쓰는 키 앞에 붙인다. 건너뛴 키의 주석도 버리지 않고 넘긴다.
    let mut before = String::new();
    for line in &lines {
        let (pair, after) = match line {
            dotenv::Line::Blank => {
                before.push('\n');
                continue;
            }
            dotenv::Line::Comment(comment) => {
                before.push_str(comment);
                before.push('\n');
                continue;
            }
            // vault.toml은 커밋되므로 주석으로 막아 둔 값은 옮기지 않고 이름만 남긴다.
            dotenv::Line::Disabled(name) => {
                let _ = writeln!(before, "# {name}=");
                skipped.push(json!({ "name": name, "reason": "commented out; value not copied" }));
                continue;
            }
            dotenv::Line::Pair { pair, comment } => (pair, comment),
        };
        if existing
            .get(pair.name.as_str())
            .is_some_and(|e| e.source() != Source::Missing)
        {
            skipped.push(json!({ "name": pair.name, "reason": "already in vault.toml" }));
            continue;
        }
        if pair.value.is_empty() {
            skipped.push(json!({ "name": pair.name, "reason": "empty" }));
            continue;
        }
        let notes = project::Notes {
            before: std::mem::take(&mut before),
            after: after.clone(),
        };
        if dotenv::is_public(&pair.name) {
            project::write_noted_entry(
                &project.file,
                options.profile,
                &pair.name,
                EntryValue::Plain(&pair.value),
                Some(&notes),
            )?;
            imported.push(json!({ "name": pair.name, "as": "value" }));
            continue;
        }
        let socket = match &mut socket {
            Some(socket) => socket,
            None => socket.insert(Socket::from_env().map_err(|_| Failure::Daemon)?),
        };
        let reference = project::create_secret(socket, &project.manifest, &pair.name, &pair.value)?;
        project::write_noted_entry(
            &project.file,
            options.profile,
            &pair.name,
            EntryValue::Reference(&reference),
            Some(&notes),
        )?;
        imported.push(json!({ "name": pair.name, "as": "ref", "ref": reference }));
    }
    if !before.trim().is_empty() {
        project::append_trailing_notes(&project.file, options.profile, &before)?;
    }
    let removed = if options.keep {
        Value::Null
    } else {
        fs::remove_file(&source).map_err(Failure::Io)?;
        ignore(&dir, &[".env", ".env.*", "!.env.example"])?;
        json!(source)
    };
    Ok(output::print(
        &json!({ "imported": imported, "skipped": skipped, "removed": removed }),
    ))
}

pub fn diff(left: &str, right: &str) -> Result<ExitCode, Failure> {
    let project = require(&cwd()?)?;
    let pick = |name: &str| (name != "default").then(|| name.to_owned());
    let (a_name, b_name) = (pick(left), pick(right));
    let a = project
        .manifest
        .env_for(a_name.as_deref())
        .map_err(|e| Failure::Usage(e.to_string()))?;
    let b = project
        .manifest
        .env_for(b_name.as_deref())
        .map_err(|e| Failure::Usage(e.to_string()))?;
    let mut socket = Socket::from_env().ok();
    let mut rows = Vec::new();
    for name in a
        .keys()
        .chain(b.keys())
        .collect::<std::collections::BTreeSet<_>>()
    {
        let status = match (a.get(name), b.get(name)) {
            (Some(_), None) => format!("only in {left}"),
            (None, Some(_)) => format!("only in {right}"),
            (Some(x), Some(y)) => compare(x, y, socket.as_mut()).to_owned(),
            (None, None) => continue,
        };
        rows.push(json!({ "name": name, "status": status }));
    }
    Ok(output::print(
        &json!({ "left": left, "right": right, "keys": rows }),
    ))
}

// 값은 출력하지 않는다. 참조가 달라도 가리키는 값이 같을 수 있어 데몬이 열려 있으면 값끼리 비교한다.
fn compare(a: &Entry, b: &Entry, socket: Option<&mut Socket>) -> &'static str {
    match (a.source(), b.source()) {
        (x, y) if x == y => "same",
        (Source::Reference(x), Source::Reference(y)) => match socket {
            Some(socket) => match (resolve(socket, x), resolve(socket, y)) {
                (Ok(x), Ok(y)) if x.expose() == y.expose() => "same value",
                (Ok(_), Ok(_)) => "different",
                _ => "unknown",
            },
            None => "different reference",
        },
        (Source::Missing, _) | (_, Source::Missing) => "missing",
        _ => "different",
    }
}

pub fn resolve_all(manifest: &Manifest, profile: Option<&str>) -> Result<BTreeMap<String, Secret>, Failure> {
    let mut out = BTreeMap::new();
    let mut socket = None;
    let mut providers = Vec::new();
    for (name, entry) in manifest
        .env_for(profile)
        .map_err(|e| Failure::Usage(e.to_string()))?
    {
        let value = match entry.source() {
            Source::Value(value) => Secret::new(&value),
            Source::Reference(reference) => {
                let socket = match &mut socket {
                    Some(socket) => socket,
                    None => socket.insert(Socket::from_env().map_err(|_| Failure::Daemon)?),
                };
                resolve(socket, reference)?
            }
            Source::Sealed(armored) => {
                let socket = match &mut socket {
                    Some(socket) => socket,
                    None => socket.insert(Socket::from_env().map_err(|_| Failure::Daemon)?),
                };
                let cwd = cwd()?;
                let root = project::root(project::find(&cwd)?.as_ref(), &cwd);
                crate::sealed::open_via_daemon(socket, &root, name, armored)?
            }
            // lease는 실행이 끝날 때 회수해야 해서 `vault run`에서만 발급한다.
            Source::Lease(_) | Source::Missing => continue,
            Source::Provider { provider, key } => {
                providers.push(crate::runtime::store::Want {
                    env: name.to_owned(),
                    provider: Some((provider.to_owned(), key.unwrap_or(name).to_owned())),
                    lease: None,
                });
                continue;
            }
        };
        out.insert(name.to_owned(), value);
    }
    if !providers.is_empty() {
        let names: Vec<&str> = providers
            .iter()
            .filter_map(|w| w.provider.as_ref().map(|(p, _)| p.as_str()))
            .collect();
        let mut filled = BTreeMap::new();
        for config in crate::runtime::configs(manifest, &names, &[]) {
            for (slot, reference) in config.references() {
                let socket = match &mut socket {
                    Some(socket) => socket,
                    None => socket.insert(Socket::from_env().map_err(|_| Failure::Daemon)?),
                };
                filled.insert(slot, resolve(socket, &reference)?);
            }
        }
        let cwd = cwd()?;
        let root = project::root(project::find(&cwd)?.as_ref(), &cwd);
        let (values, session) =
            crate::runtime::store::Session::open(Path::new(&root), manifest, &providers, &filled, "")
                .map_err(|e| Failure::Usage(e.to_string()))?;
        session.close();
        out.extend(values);
    }
    Ok(out)
}

fn dotenv_text(profile: Option<&str>) -> Result<Zeroizing<String>, Failure> {
    let project = require(&cwd()?)?;
    let missing = project
        .manifest
        .missing(profile)
        .map_err(|e| Failure::Usage(e.to_string()))?;
    if !missing.is_empty() {
        return Err(Failure::Usage(format!("no value for {}", missing.join(", "))));
    }
    let mut values = resolve_all(&project.manifest, profile)?;
    let layout = project::env_layout(&project.file, profile)?;
    Ok(render_dotenv(&layout, &mut values))
}

// vault.toml의 순서와 주석을 따른다. vault.local.toml에만 있는 키는 뒤에 이름순으로 붙인다.
fn render_dotenv(layout: &[project::Layout], values: &mut BTreeMap<String, Secret>) -> Zeroizing<String> {
    let mut text = Zeroizing::new(String::new());
    let mut pending = String::new();
    for line in layout {
        match line {
            project::Layout::Raw(raw) => {
                pending.push_str(raw);
                pending.push('\n');
            }
            project::Layout::Key { name, comment } => {
                let Some(value) = values.remove(name) else {
                    continue;
                };
                text.push_str(&std::mem::take(&mut pending));
                let _ = write!(text, "{name}={}", dotenv_quote(value.expose()).as_str());
                if let Some(comment) = comment {
                    let _ = write!(text, " {comment}");
                }
                text.push('\n');
            }
        }
    }
    for (name, value) in values.iter() {
        let _ = writeln!(text, "{name}={}", dotenv_quote(value.expose()).as_str());
    }
    text.push_str(pending.trim_end_matches('\n'));
    if !pending.trim().is_empty() {
        text.push('\n');
    }
    text
}

// .env 자리에 이름 있는 파이프를 두고, 누가 열 때마다 그때의 값을 한 번 써 준다. 잠겨 있으면 빈 내용만 준다.
pub fn mount(profile: Option<&str>, path: &str) -> Result<ExitCode, Failure> {
    use std::os::unix::fs::FileTypeExt as _;

    require(&cwd()?)?;
    let path = Path::new(path).to_path_buf();
    match fs::symlink_metadata(&path) {
        Ok(meta) if meta.file_type().is_fifo() => fs::remove_file(&path).map_err(Failure::Io)?,
        Ok(_) => {
            return Err(Failure::Usage(format!(
                "{} is a real file; move it into Vault first with `vault env import`",
                path.display()
            )));
        }
        Err(_) => {}
    }
    nix::unistd::mkfifo(
        &path,
        nix::sys::stat::Mode::S_IRUSR | nix::sys::stat::Mode::S_IWUSR,
    )
    .map_err(|e| Failure::Io(io::Error::from(e)))?;
    let cleanup = path.clone();
    let mut signals = signal_hook::iterator::Signals::new([
        signal_hook::consts::SIGINT,
        signal_hook::consts::SIGTERM,
        signal_hook::consts::SIGHUP,
    ])
    .map_err(Failure::Io)?;
    std::thread::spawn(move || {
        if signals.forever().next().is_some() {
            let _ = fs::remove_file(&cleanup);
            std::process::exit(130);
        }
    });
    if io::stderr().is_terminal() {
        let _ = writeln!(io::stderr(), "vault: serving {} until Ctrl-C", path.display());
    }
    loop {
        let Ok(mut pipe) = OpenOptions::new().write(true).open(&path) else {
            break;
        };
        let text = dotenv_text(profile).unwrap_or_default();
        let _ = pipe.write_all(text.as_bytes());
        drop(pipe);
        drop(text);
        // 읽는 쪽이 파이프를 닫기 전에 다시 열면 같은 읽기에 두 번 쓰게 된다. 닫을 틈을 준다.
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let _ = fs::remove_file(&path);
    Ok(ExitCode::SUCCESS)
}

pub fn export(profile: Option<&str>, fifo: Option<&str>) -> Result<ExitCode, Failure> {
    let text = dotenv_text(profile)?;
    match fifo {
        None => io::stdout().write_all(text.as_bytes()).map_err(Failure::Io)?,
        // 디스크에 평문을 남기지 않으려고 이름 있는 파이프로 한 번만 내준다. 읽는 쪽이 열 때까지 기다린다.
        Some(path) => {
            let path = Path::new(path);
            nix::unistd::mkfifo(
                path,
                nix::sys::stat::Mode::S_IRUSR | nix::sys::stat::Mode::S_IWUSR,
            )
            .map_err(|e| Failure::Io(io::Error::from(e)))?;
            let written = OpenOptions::new()
                .write(true)
                .open(path)
                .and_then(|mut pipe| pipe.write_all(text.as_bytes()));
            let _ = fs::remove_file(path);
            written.map_err(Failure::Io)?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn dotenv_quote(value: &str) -> Zeroizing<String> {
    let mut out = Zeroizing::new(String::with_capacity(value.len() + 2));
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn shell(name: &str) -> Result<Shell, Failure> {
    Shell::parse(name).ok_or_else(|| Failure::Usage(format!("unsupported shell `{name}`; use zsh or fish")))
}

pub fn activate(name: &str) -> Result<ExitCode, Failure> {
    let shell = shell(name)?;
    let mut script = shell::activate(shell).to_owned();
    for command in crate::config::shell_agents() {
        if dotenv::is_name(&command.replace('-', "_")) {
            script.push_str(&shell::wrap_agent(shell, &command));
        }
    }
    for plugin in crate::plugin::installed() {
        script.push_str(&shell::wrap_plugin(shell, &plugin.id, &plugin.executable));
    }
    io::stdout().write_all(script.as_bytes()).map_err(Failure::Io)?;
    Ok(ExitCode::SUCCESS)
}

pub fn deactivate(name: &str) -> Result<ExitCode, Failure> {
    let script = shell::deactivate(shell(name)?, &loaded());
    io::stdout().write_all(script.as_bytes()).map_err(Failure::Io)?;
    Ok(ExitCode::SUCCESS)
}

fn loaded() -> Vec<String> {
    std::env::var(shell::LOADED_VAR)
        .unwrap_or_default()
        .split(',')
        .filter(|n| dotenv::is_name(n))
        .map(str::to_owned)
        .collect()
}

fn verbosity() -> Verbosity {
    if let Some(v) = std::env::var("VAULT_SHELL_OUTPUT")
        .ok()
        .as_deref()
        .and_then(Verbosity::parse)
    {
        return v;
    }
    crate::config::read()
        .get("shell")
        .and_then(|shell| shell.get("output"))
        .and_then(|output| output.as_str())
        .and_then(Verbosity::parse)
        .unwrap_or(Verbosity::Normal)
}

fn agent_shell() -> bool {
    shell::AGENT_VARS
        .iter()
        .any(|(v, _)| std::env::var_os(v).is_some())
}

fn stamp(file: &Path) -> String {
    fs::metadata(file).map_or_else(|_| "-".into(), |m| format!("{}:{}", m.mtime(), m.mtime_nsec()))
}

struct Daemon {
    socket: Option<Socket>,
    unlocked: bool,
    revision: u64,
}

fn daemon() -> Daemon {
    let Ok(mut socket) = Socket::from_env() else {
        return NO_DAEMON;
    };
    match project::call(&mut socket, "daemon.status", json!({})) {
        Ok(status) => Daemon {
            unlocked: status.get("locked") == Some(&Value::Bool(false)),
            revision: status.get("revision").and_then(Value::as_u64).unwrap_or(0),
            socket: Some(socket),
        },
        Err(_) => NO_DAEMON,
    }
}

const NO_DAEMON: Daemon = Daemon {
    socket: None,
    unlocked: false,
    revision: 0,
};

#[derive(Default)]
struct Collected {
    desired: BTreeMap<String, Zeroizing<String>>,
    secret_keys: Vec<String>,
    skipped: Vec<(String, String)>,
    failed: bool,
    locked: bool,
}

// 프롬프트마다 돈다. 프롬프트나 Touch ID는 절대 띄우지 않고, 바뀐 게 없으면 바로 끝낸다.
pub fn hook_env(name: &str) -> Result<ExitCode, Failure> {
    let shell = shell(name)?;
    let previously = loaded();
    let project = project::find(&cwd()?).ok().flatten();
    if project.is_none() && previously.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    let agent = agent_shell();
    let needs_daemon = project.as_ref().is_some_and(|p| {
        p.manifest.env.values().any(Entry::is_secret)
            || p.manifest
                .profiles
                .values()
                .any(|pr| pr.env.values().any(Entry::is_secret))
    });
    let mut daemon = if needs_daemon { daemon() } else { NO_DAEMON };
    let fingerprint = fingerprint(project.as_ref(), &daemon, agent);
    if std::env::var(shell::STATE_VAR).ok().as_deref() == Some(fingerprint.as_str()) {
        return Ok(ExitCode::SUCCESS);
    }
    let profile = project::profile(None);
    let collected = match &project {
        Some(project) => match collect(
            &project.manifest,
            profile.as_deref(),
            &mut daemon,
            agent,
            &previously,
        ) {
            Ok(collected) => collected,
            Err(message) => {
                let _ = writeln!(io::stderr(), "vault: {message}");
                return Ok(ExitCode::SUCCESS);
            }
        },
        None => Collected::default(),
    };
    let current = |key: &str| std::env::var(key).ok().map(Zeroizing::new);
    let plan = shell::plan(&collected.desired, &previously, &current);
    let mut script = Zeroizing::new(String::new());
    for key in &plan.changed {
        if let Some(value) = collected.desired.get(key) {
            script.push_str(&shell::export(shell, key, value));
        }
    }
    for key in &plan.removed {
        script.push_str(&shell::unset(shell, key));
    }
    script.push_str(&shell::export(shell, shell::LOADED_VAR, &plan.loaded.join(",")));
    script.push_str(&shell::export(
        shell,
        shell::SECRET_KEYS_VAR,
        &collected.secret_keys.join(","),
    ));
    // 못 가져온 키가 있으면 다음 프롬프트에서 다시 해 본다.
    let state = if collected.failed {
        String::new()
    } else {
        fingerprint
    };
    script.push_str(&shell::export(shell, shell::STATE_VAR, &state));
    let here = project
        .as_ref()
        .and_then(|p| p.file.parent())
        .map_or_default(|d| d.display().to_string());
    let verbosity = verbosity();
    if collected.locked {
        if std::env::var(shell::LOCKED_VAR).ok().as_deref() != Some(here.as_str())
            && verbosity != Verbosity::None
        {
            let _ = writeln!(io::stderr(), "vault: locked, run vault unlock");
        }
        script.push_str(&shell::export(shell, shell::LOCKED_VAR, &here));
    } else {
        script.push_str(&shell::unset(shell, shell::LOCKED_VAR));
    }
    report(verbosity, &plan, &collected.skipped, &here, profile.as_deref());
    io::stdout().write_all(script.as_bytes()).map_err(Failure::Io)?;
    Ok(ExitCode::SUCCESS)
}

fn fingerprint(project: Option<&Project>, daemon: &Daemon, agent: bool) -> String {
    let mut vars: Vec<(String, String)> = std::env::vars()
        .filter(|(k, _)| k.starts_with("VAULT_") && k != "VAULT_SHELL_OUTPUT")
        .collect();
    vars.sort();
    let mut fingerprint = format!("agent={agent};");
    for (k, v) in &vars {
        let _ = write!(fingerprint, "{k}={v};");
    }
    if let Some(project) = project {
        let local = project.file.with_file_name(manifest::LOCAL_FILE);
        let _ = write!(
            fingerprint,
            "{}={};{};rev={};unlocked={}",
            project.file.display(),
            stamp(&project.file),
            stamp(&local),
            daemon.revision,
            daemon.unlocked
        );
    }
    fingerprint
}

fn collect(
    manifest: &Manifest,
    profile: Option<&str>,
    daemon: &mut Daemon,
    agent: bool,
    previously: &[String],
) -> Result<Collected, String> {
    let mut out = Collected::default();
    for (key, entry) in manifest.env_for(profile).map_err(|e| e.to_string())? {
        if let Err(skip) = shell::admit(entry, manifest.shell.load, agent) {
            out.skipped.push((key.to_owned(), skip.reason()));
            continue;
        }
        match entry.source() {
            Source::Value(value) => {
                out.desired.insert(key.to_owned(), Zeroizing::new(value));
            }
            Source::Reference(reference) => {
                out.secret_keys.push(key.to_owned());
                let socket = daemon.socket.as_mut().filter(|_| daemon.unlocked);
                if let Some(socket) = socket {
                    match resolve_without_prompt(socket, reference) {
                        Ok(Some(value)) => {
                            out.desired
                                .insert(key.to_owned(), Zeroizing::new(value.expose().to_owned()));
                        }
                        Ok(None) => out.skipped.push((
                            key.to_owned(),
                            "asks again before it is read; use vault run".into(),
                        )),
                        Err(_) => {
                            out.failed = true;
                            out.skipped
                                .push((key.to_owned(), "could not read the reference".into()));
                        }
                    }
                } else {
                    out.locked = true;
                    // 잠겨도 이미 올린 값은 그대로 둔다. 셸을 쓰다가 갑자기 값이 사라지지 않게.
                    let kept = previously
                        .iter()
                        .any(|p| p == key)
                        .then(|| std::env::var(key).ok())
                        .flatten();
                    if let Some(current) = kept {
                        out.desired.insert(key.to_owned(), Zeroizing::new(current));
                    }
                }
            }
            Source::Sealed(armored) => {
                out.secret_keys.push(key.to_owned());
                let socket = daemon.socket.as_mut().filter(|_| daemon.unlocked);
                let opened = socket.and_then(|socket| {
                    let cwd = std::env::current_dir().ok()?;
                    let root = project::root(project::find(&cwd).ok().flatten().as_ref(), &cwd);
                    crate::sealed::open_via_daemon(socket, &root, key, armored).ok()
                });
                match opened {
                    Some(value) => {
                        out.desired
                            .insert(key.to_owned(), Zeroizing::new(value.expose().to_owned()));
                    }
                    None => out
                        .skipped
                        .push((key.to_owned(), "could not open the sealed value".into())),
                }
            }
            Source::Missing => out.skipped.push((key.to_owned(), "no value".into())),
            Source::Provider { .. } | Source::Lease(_) => {
                out.skipped.push((key.to_owned(), "only with vault run".into()));
            }
        }
    }
    Ok(out)
}

fn report(
    verbosity: Verbosity,
    plan: &shell::Plan,
    skipped: &[(String, String)],
    here: &str,
    profile: Option<&str>,
) {
    let mut err = io::stderr().lock();
    match verbosity {
        Verbosity::None => {}
        Verbosity::Normal => {
            let width = std::env::var("COLUMNS")
                .ok()
                .and_then(|c| c.parse().ok())
                .unwrap_or(80);
            if let Some(line) = shell::summary(plan, width) {
                let _ = writeln!(err, "{line}");
            }
        }
        Verbosity::Debug => {
            let _ = writeln!(
                err,
                "vault: hook-env in {here} (profile {})",
                profile.unwrap_or("default")
            );
            let _ = writeln!(err, "vault: loaded {} secret(s):", plan.changed.len());
            for key in &plan.changed {
                let _ = writeln!(err, "  + {key}");
            }
            for key in &plan.removed {
                let _ = writeln!(err, "  - {key}");
            }
            if !skipped.is_empty() {
                let _ = writeln!(err, "vault: skipped {} secret(s):", skipped.len());
                for (key, why) in skipped {
                    let _ = writeln!(err, "  ~ {key} ({why})");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use vault_core::model::Secret;

    use super::render_dotenv;
    use crate::project::Layout;

    #[test]
    fn export_follows_the_manifest_order_and_comments() {
        let layout = vec![
            Layout::Raw("# Database".into()),
            Layout::Key {
                name: "DB".into(),
                comment: Some("# local".into()),
            },
            Layout::Raw(String::new()),
            Layout::Key {
                name: "API".into(),
                comment: None,
            },
            Layout::Raw("# end".into()),
        ];
        let mut values = BTreeMap::from([
            ("API".to_owned(), Secret::new("a")),
            ("DB".to_owned(), Secret::new("d")),
            ("LOCAL".to_owned(), Secret::new("l")),
        ]);
        let text = render_dotenv(&layout, &mut values);
        assert_eq!(
            text.as_str(),
            "# Database\nDB=\"d\" # local\n\nAPI=\"a\"\nLOCAL=\"l\"\n# end\n"
        );
    }
}
