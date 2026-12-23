use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use vault_core::wire::{ErrorCode, Request, Response};

use crate::client::{self, Socket, Transport};
use crate::output;

const POLL: Duration = Duration::from_millis(300);

fn send(op: &str) -> Result<Response, ExitCode> {
    let request = Request {
        op: format!("daemon.{op}"),
        input: json!({}),
        caller: client::caller(),
    };
    Socket::from_env()
        .and_then(|mut socket| socket.send(&request))
        .map_err(|_| output::fail("daemon_unavailable", "vaultd is not running", 1))
}

pub fn status() -> ExitCode {
    send("status").map_or_else(|exit| exit, output::response)
}

pub fn lock() -> ExitCode {
    send("lock").map_or_else(|exit| exit, output::response)
}

// 데몬은 Touch ID를 직접 묻지 못한다. 요청만 남기고 앱이 잠금을 풀 때까지 기다린다.
pub fn unlock(timeout: Duration) -> ExitCode {
    match send("unlock") {
        Err(exit) => return exit,
        Ok(Response::Error {
            code: ErrorCode::Locked,
            ..
        }) => {}
        Ok(other) => return output::response(other),
    }
    let mut err = io::stderr().lock();
    if err.is_terminal() {
        let _ = writeln!(err, "vault: approve with Touch ID in Vault");
    }
    drop(err);
    let started = Instant::now();
    while started.elapsed() < timeout {
        thread::sleep(POLL);
        match send("status") {
            Err(exit) => return exit,
            Ok(Response::Ok(status)) if status.get("locked") == Some(&Value::Bool(false)) => {
                return output::print(&status);
            }
            Ok(Response::Ok(status)) if status.get("unlock_declined") == Some(&Value::Bool(true)) => {
                return output::fail("locked", "Touch ID was canceled", 3);
            }
            Ok(_) => {}
        }
    }
    output::fail("locked", "Vault is still locked", 3)
}

// 에이전트는 승인을 기다리며 멈추지 않는다. 기다릴지는 이 명령으로 스스로 정한다.
pub fn wait_approval(id: &str, timeout: Duration) -> ExitCode {
    let started = Instant::now();
    loop {
        let request = Request {
            op: "daemon.approval".into(),
            input: json!({ "id": id }),
            caller: client::caller(),
        };
        let Ok(response) = Socket::from_env().and_then(|mut socket| socket.send(&request)) else {
            return output::fail("daemon_unavailable", "vaultd is not running", 1);
        };
        let Response::Ok(answer) = response else {
            return output::response(response);
        };
        match answer.get("status").and_then(Value::as_str) {
            Some("approved") => return output::print(&answer),
            Some("denied") => return output::fail("denied", "the person said no", 5),
            Some("expired") => return output::fail("not_found", "the request expired; ask again", 6),
            _ => {}
        }
        if started.elapsed() >= timeout {
            return output::fail("approval_required", &format!("no answer yet to {id}"), 4);
        }
        thread::sleep(POLL);
    }
}

pub fn request_secret(name: &str, description: Option<&str>) -> ExitCode {
    let project = std::env::current_dir().ok().map_or_default(|cwd| {
        let found = crate::project::find(&cwd).ok().flatten();
        crate::project::root(found.as_ref(), &cwd)
    });
    let request = Request {
        op: "daemon.request".into(),
        input: json!({ "kind": "secret", "name": name, "description": description, "project": project }),
        caller: client::caller(),
    };
    match Socket::from_env().and_then(|mut socket| socket.send(&request)) {
        Ok(response) => output::response(response),
        Err(_) => output::fail("daemon_unavailable", "vaultd is not running", 1),
    }
}
