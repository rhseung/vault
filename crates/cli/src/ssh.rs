use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use vault_core::registry::Caller;
use vault_core::ssh::agent::{self, Message};
use vault_core::wire::{self, Request, Response};

use crate::client::{Socket, Transport};
use crate::output;
use crate::refs::Failure;

const POLL: Duration = Duration::from_millis(300);
// Touch ID를 기다리는 시간. ssh 자체 시간 제한보다 짧게 둔다.
const APPROVAL_WAIT: Duration = Duration::from_secs(60);
const UNLOCK_WAIT: Duration = Duration::from_secs(30);

fn call(transport: &mut impl Transport, op: &str, input: Value) -> Option<Response> {
    transport
        .send(&Request {
            op: op.into(),
            input,
            caller: Caller::Human,
        })
        .ok()
}

fn locked(response: &Response) -> bool {
    matches!(
        response,
        Response::Error {
            code: wire::ErrorCode::Locked,
            ..
        }
    )
}

fn wait_unlocked(
    transport: &mut impl Transport,
    op: &str,
    input: &Value,
    wait: Duration,
) -> Option<Response> {
    let started = Instant::now();
    loop {
        let response = call(transport, op, input.clone())?;
        if !locked(&response) || started.elapsed() >= wait {
            return Some(response);
        }
        thread::sleep(POLL);
    }
}

fn wait_approved(transport: &mut impl Transport, id: &str, wait: Duration) -> Option<Value> {
    let started = Instant::now();
    loop {
        let Response::Ok(answer) = call(transport, "daemon.approval", json!({ "id": id }))? else {
            return None;
        };
        match answer.get("status").and_then(Value::as_str) {
            Some("approved") => return answer.get("result").cloned(),
            Some("denied" | "expired") => return None,
            _ => {}
        }
        if started.elapsed() >= wait {
            return None;
        }
        thread::sleep(POLL);
    }
}

pub fn answer(transport: &mut impl Transport, message: &Message, waits: (Duration, Duration)) -> Vec<u8> {
    let (unlock, approval) = waits;
    match message {
        Message::RequestIdentities => {
            let keys = match wait_unlocked(transport, "daemon.ssh.keys", &json!({}), unlock) {
                Some(Response::Ok(out)) => out["keys"].as_array().cloned().unwrap_or_default(),
                _ => Vec::new(),
            };
            let keys: Vec<(Vec<u8>, String)> = keys
                .iter()
                .filter_map(|k| {
                    let blob = STANDARD.decode(k["key"].as_str()?).ok()?;
                    Some((blob, k["comment"].as_str().unwrap_or_default().to_owned()))
                })
                .collect();
            agent::identities(&keys)
        }
        Message::Sign { key, data, flags } => {
            let input = json!({
                "key": STANDARD.encode(key),
                "data": STANDARD.encode(data),
                "flags": flags,
                "client": "ssh",
            });
            let result = match wait_unlocked(transport, "daemon.ssh.sign", &input, unlock) {
                Some(Response::Ok(out)) => Some(out),
                Some(Response::NeedsApproval { id: Some(id), .. }) => wait_approved(transport, &id, approval),
                _ => None,
            };
            result
                .and_then(|r| STANDARD.decode(r["signature"].as_str()?).ok())
                .map_or_else(agent::failure, |sig| agent::signature(&sig))
        }
        Message::Other(_) => agent::failure(),
    }
}

fn serve_client(mut stream: UnixStream) -> io::Result<()> {
    loop {
        let mut header = [0u8; 4];
        match stream.read_exact(&mut header) {
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            other => other?,
        }
        let len = agent::frame_len(header).map_err(io::Error::other)?;
        let mut body = vec![0u8; len];
        stream.read_exact(&mut body)?;
        let reply = match Message::parse(&body) {
            Ok(message) => {
                let mut socket = Socket::from_env()?;
                answer(&mut socket, &message, (UNLOCK_WAIT, APPROVAL_WAIT))
            }
            Err(_) => agent::failure(),
        };
        stream.write_all(&reply)?;
    }
}

pub fn default_path() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| wire::default_ssh_socket(Path::new(&home)))
}

pub fn agent(path: Option<&str>) -> Result<ExitCode, Failure> {
    let path = path
        .map(PathBuf::from)
        .or_else(default_path)
        .ok_or_else(|| Failure::Usage("set HOME or pass --socket".into()))?;
    if let Some(dir) = path.parent() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(Failure::Io)?;
    }
    match fs::remove_file(&path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(Failure::Io(e)),
        _ => {}
    }
    let listener = UnixListener::bind(&path).map_err(Failure::Io)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).map_err(Failure::Io)?;
    let _ = writeln!(io::stderr(), "vault: export SSH_AUTH_SOCK={}", path.display());
    for stream in listener.incoming() {
        let stream = stream.map_err(Failure::Io)?;
        thread::spawn(move || {
            // 한 연결의 오류는 그 연결만 끝낸다.
            let _ = serve_client(stream);
        });
    }
    Ok(ExitCode::SUCCESS)
}

pub fn list() -> Result<ExitCode, Failure> {
    let mut socket = Socket::from_env().map_err(|_| Failure::Daemon)?;
    match call(&mut socket, "daemon.ssh.keys", json!({})).ok_or(Failure::Daemon)? {
        Response::Ok(out) => {
            let keys: Vec<Value> = out["keys"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|k| json!({ "item": k["item"], "title": k["title"], "fingerprint": k["fingerprint"], "public_key": openssh(k) }))
                .collect();
            Ok(output::print(&json!({ "keys": keys })))
        }
        other => Err(Failure::Response(other)),
    }
}

fn openssh(key: &Value) -> Option<String> {
    let blob = STANDARD.decode(key["key"].as_str()?).ok()?;
    let public = ssh_public(&blob)?;
    Some(format!("{} {}", public, key["key"].as_str()?))
}

// 키 블롭 맨 앞의 문자열이 알고리즘 이름이다(ssh-ed25519 등).
fn ssh_public(blob: &[u8]) -> Option<String> {
    let len = usize::try_from(u32::from_be_bytes(blob.get(..4)?.try_into().ok()?)).ok()?;
    String::from_utf8(blob.get(4..4 + len)?.to_vec()).ok()
}

pub fn git_settings(public_key: &str) -> Vec<(&'static str, String)> {
    vec![
        ("gpg.format", "ssh".into()),
        ("user.signingkey", format!("key::{public_key}")),
        ("commit.gpgsign", "true".into()),
        ("tag.gpgsign", "true".into()),
    ]
}

// Git은 user.signingkey가 key::로 시작하면 ssh-keygen -Y sign을 에이전트(-U)로 부른다. 개인 키 파일이 필요 없다.
pub fn git_setup(item: &str, local: bool) -> Result<ExitCode, Failure> {
    let mut socket = Socket::from_env().map_err(|_| Failure::Daemon)?;
    let keys = match call(&mut socket, "daemon.ssh.keys", json!({})).ok_or(Failure::Daemon)? {
        Response::Ok(out) => out["keys"].as_array().cloned().unwrap_or_default(),
        other => return Err(Failure::Response(other)),
    };
    let key = keys
        .iter()
        .find(|k| k["item"] == item || k["title"] == item)
        .ok_or_else(|| Failure::Usage(format!("no SSH key item `{item}`")))?;
    let public = openssh(key).ok_or_else(|| Failure::Usage("the key has no public part".into()))?;
    for (name, value) in git_settings(&public) {
        let status = Command::new("git")
            .args(["config", if local { "--local" } else { "--global" }, name, &value])
            .status()
            .map_err(Failure::Io)?;
        if !status.success() {
            return Err(Failure::Usage(format!("git config {name} failed")));
        }
    }
    let sock = default_path().map_or_default(|p| p.display().to_string());
    Ok(output::print(&json!({
        "signing_key": public,
        "scope": if local { "local" } else { "global" },
        "ssh_auth_sock": sock,
    })))
}

// 키 파일을 Vault에 옮긴 뒤에는 디스크의 평문 사본을 지우는 것이 목적이라 기본으로 지운다. 공개키 파일은 남긴다.
pub fn import(file: &str, title: Option<&str>, keep: bool) -> Result<ExitCode, Failure> {
    let path = Path::new(file);
    let text = zeroize::Zeroizing::new(fs::read_to_string(path).map_err(Failure::Io)?);
    let mut socket = Socket::from_env().map_err(|_| Failure::Daemon)?;
    let mut input = json!({ "private_key": text.as_str() });
    if let Some(title) = title {
        input["title"] = json!(title);
    }
    let out = crate::project::call(&mut socket, "item.ssh-import", input)?;
    if !keep {
        fs::remove_file(path).map_err(Failure::Io)?;
    }
    Ok(output::print(&json!({
        "item": out["id"],
        "fingerprint": out["fingerprint"],
        "existing": out["existing"],
        "deleted": !keep,
    })))
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;

    struct Script {
        sent: Vec<String>,
        replies: VecDeque<Response>,
    }

    impl Transport for Script {
        fn send(&mut self, request: &Request) -> io::Result<Response> {
            self.sent.push(request.op.clone());
            self.replies
                .pop_front()
                .ok_or_else(|| io::Error::other("no reply"))
        }
    }

    const NO_WAIT: (Duration, Duration) = (Duration::ZERO, Duration::ZERO);

    #[test]
    fn signs_after_the_person_approves() {
        let mut script = Script {
            sent: Vec::new(),
            replies: VecDeque::from([
                Response::NeedsApproval {
                    op: "daemon.ssh.sign".into(),
                    message: String::new(),
                    id: Some("a1".into()),
                },
                Response::Ok(
                    json!({ "status": "approved", "result": { "signature": STANDARD.encode(b"SIG") } }),
                ),
            ]),
        };
        let message = Message::Sign {
            key: b"K".to_vec(),
            data: b"D".to_vec(),
            flags: 0,
        };
        assert_eq!(answer(&mut script, &message, NO_WAIT), agent::signature(b"SIG"));
        assert_eq!(script.sent, ["daemon.ssh.sign", "daemon.approval"]);
    }

    #[test]
    fn fails_when_denied_and_lists_nothing_when_locked() {
        let mut script = Script {
            sent: Vec::new(),
            replies: VecDeque::from([
                Response::NeedsApproval {
                    op: "daemon.ssh.sign".into(),
                    message: String::new(),
                    id: Some("a1".into()),
                },
                Response::Ok(json!({ "status": "denied" })),
                Response::Error {
                    code: wire::ErrorCode::Locked,
                    message: String::new(),
                },
            ]),
        };
        let sign = Message::Sign {
            key: vec![],
            data: vec![],
            flags: 0,
        };
        assert_eq!(answer(&mut script, &sign, NO_WAIT), agent::failure());
        assert_eq!(
            answer(&mut script, &Message::RequestIdentities, NO_WAIT),
            agent::identities(&[])
        );
    }

    #[test]
    fn git_uses_the_agent_key_literally() {
        let settings = git_settings("ssh-ed25519 AAAA");
        assert!(settings.contains(&("user.signingkey", "key::ssh-ed25519 AAAA".into())));
        assert!(settings.contains(&("gpg.format", "ssh".into())));
        assert_eq!(ssh_public(&[0, 0, 0, 3, b'a', b'b', b'c', 9]), Some("abc".into()));
    }
}
