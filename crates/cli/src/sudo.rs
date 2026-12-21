use std::io::{self, Write};
use std::process::{Command, ExitCode};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use vault_core::wire::{Request, Response};
use zeroize::Zeroizing;

use crate::client::{self, Socket, Transport};
use crate::output;

// sudo -A가 이 프로그램을 SUDO_ASKPASS로 부른다. 표시는 환경 변수로 하고, sudo는 기본으로 환경을 지워 명령까지 새지 않는다.
const MARK: &str = "VAULT_ASKPASS";
const APP: &str = "sudo";
const POLL: Duration = Duration::from_millis(500);
const APPROVAL_WAIT: Duration = Duration::from_secs(120);

pub fn is_askpass(args: &[String]) -> bool {
    std::env::var_os(MARK).is_some()
        && args.len() == 2
        && args
            .get(1)
            .is_some_and(|prompt| crate::commands::command().find_subcommand(prompt).is_none())
}

fn send(op: &str, input: Value) -> io::Result<Response> {
    Socket::from_env()?.send(&Request {
        op: op.into(),
        input,
        caller: client::caller(),
    })
}

pub fn command(matches: &clap::ArgMatches) -> ExitCode {
    let argv: Vec<String> = matches
        .get_many::<String>("command")
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    run(matches.get_one::<String>("item").map(String::as_str), &argv)
}

fn run(item: Option<&str>, argv: &[String]) -> ExitCode {
    if let Some(item) = item {
        match send(
            "autofill.universal-result",
            json!({ "app": APP, "item": item, "link": true }),
        ) {
            Ok(Response::Ok(_)) => {}
            Ok(other) => return output::response(other),
            Err(_) => return output::fail("daemon_unavailable", "vaultd is not running", 1),
        }
    }
    let Ok(me) = std::env::current_exe() else {
        return output::fail("io", "cannot find the vault binary", 1);
    };
    match Command::new("sudo")
        .arg("-A")
        .args(argv)
        .env("SUDO_ASKPASS", me)
        .env(MARK, "1")
        .status()
    {
        Ok(status) => ExitCode::from(u8::try_from(status.code().unwrap_or(1)).unwrap_or(1)),
        Err(error) => output::fail("io", &error.to_string(), 1),
    }
}

// sudo가 읽는 표준 출력에만 쓴다. 실패하면 아무것도 쓰지 않고 이유는 표준 오류로 낸다.
pub fn askpass() -> ExitCode {
    let reply = send(
        "autofill.universal-values",
        json!({ "app": APP, "fill": "password" }),
    );
    let result = match reply {
        Ok(Response::Ok(out)) => Some(out),
        Ok(Response::NeedsApproval { id: Some(id), .. }) => approved(&id),
        Ok(Response::NeedsApproval { message, .. } | Response::Error { message, .. }) => {
            let _ = writeln!(io::stderr(), "vault: {message}");
            None
        }
        Err(_) => {
            let _ = writeln!(io::stderr(), "vault: vaultd is not running");
            None
        }
    };
    let Some(out) = result else {
        return ExitCode::from(1);
    };
    let value = Zeroizing::new(out["steps"][0]["value"].as_str().map_or_default(str::to_owned));
    if value.is_empty() {
        let _ = writeln!(
            io::stderr(),
            "vault: link a login first: vault sudo --item <name> -- <command>"
        );
        return ExitCode::from(1);
    }
    let mut stdout = io::stdout().lock();
    if stdout
        .write_all(value.as_bytes())
        .and_then(|()| stdout.write_all(b"\n"))
        .is_err()
    {
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

fn approved(id: &str) -> Option<Value> {
    let _ = writeln!(io::stderr(), "vault: approve on your Mac");
    let started = Instant::now();
    while started.elapsed() < APPROVAL_WAIT {
        let Ok(Response::Ok(answer)) = send("daemon.approval", json!({ "id": id })) else {
            return None;
        };
        match answer.get("status").and_then(Value::as_str) {
            Some("approved") => return answer.get("result").cloned(),
            Some("pending") => thread::sleep(POLL),
            _ => return None,
        }
    }
    None
}
