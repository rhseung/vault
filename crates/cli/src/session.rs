use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use vault_core::registry::Caller;
use vault_core::wire::{ErrorCode, Request, Response};

use crate::client::{Socket, Transport};
use crate::output;

const POLL: Duration = Duration::from_millis(300);

fn send(op: &str) -> Result<Response, ExitCode> {
    let request = Request {
        op: format!("daemon.{op}"),
        input: json!({}),
        caller: Caller::Human,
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
            Ok(_) => {}
        }
    }
    output::fail("locked", "Vault is still locked", 3)
}
