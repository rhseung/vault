use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;

use serde_json::{Map, Value, json};
use vault_core::wire::{ErrorCode, Response};

pub fn print(value: &Value) -> ExitCode {
    let mut out = io::stdout().lock();
    let written = if out.is_terminal() {
        serde_json::to_writer_pretty(&mut out, value)
    } else {
        serde_json::to_writer(&mut out, value)
    };
    match written
        .map_err(io::Error::from)
        .and_then(|()| out.write_all(b"\n"))
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

fn hint(code: &str) -> Option<(&'static str, bool, &'static str)> {
    Some(match code {
        "locked" => (
            "run `vault unlock`, or ask the person to unlock Vault",
            true,
            "vault docs exit-codes",
        ),
        "daemon_unavailable" => (
            "open the Vault app, which starts vaultd",
            true,
            "vault docs exit-codes",
        ),
        "approval_required" => (
            "tell the person what you need, then `vault approval wait <approval_id>`",
            true,
            "vault docs grant",
        ),
        "out_of_grant" => (
            "use `vault run -- <command>` instead, or ask the person to widen the grant",
            false,
            "vault docs grant",
        ),
        "not_found" => (
            "check the name with `vault schema` or `vault cli search`",
            false,
            "vault docs vault-toml",
        ),
        "usage" => (
            "find the right command with `vault cli search \"<what you want>\"`",
            false,
            "vault docs",
        ),
        "force_required" => (
            "run it again with --force, or --dry-run to see the change",
            false,
            "vault docs",
        ),
        _ => return None,
    })
}

pub fn error_body(code: &str, message: &str) -> Map<String, Value> {
    let mut body = Map::new();
    body.insert("code".into(), json!(code));
    body.insert("message".into(), json!(message));
    if let Some((hint, retryable, docs)) = hint(code) {
        body.insert("hint".into(), json!(hint));
        body.insert("retryable".into(), json!(retryable));
        body.insert("docs".into(), json!(docs));
    } else {
        body.insert("retryable".into(), json!(false));
    }
    body
}

pub fn fail_with(body: &Map<String, Value>, exit: u8) -> ExitCode {
    let mut err = io::stderr().lock();
    let _ = if err.is_terminal() {
        let message = body.get("message").and_then(Value::as_str).unwrap_or_default();
        match body.get("hint").and_then(Value::as_str) {
            Some(hint) => writeln!(err, "vault: {message}\n  {hint}"),
            None => writeln!(err, "vault: {message}"),
        }
    } else {
        writeln!(err, "{}", Value::Object(body.clone()))
    };
    ExitCode::from(exit)
}

pub fn fail(code: &str, message: &str, exit: u8) -> ExitCode {
    fail_with(&error_body(code, message), exit)
}

pub fn response(response: Response) -> ExitCode {
    match response {
        Response::Ok(value) => print(&value),
        Response::NeedsApproval { message, id, .. } => {
            let mut body = error_body("approval_required", &message);
            if let Some(id) = id {
                body.insert(
                    "hint".into(),
                    json!(format!(
                        "tell the person what you need, then `vault approval wait {id}`"
                    )),
                );
                body.insert("approval_id".into(), json!(id));
            }
            fail_with(&body, 4)
        }
        Response::Error { code, message } => {
            let (name, exit) = match code {
                ErrorCode::UnknownOp | ErrorCode::Input => ("usage", 2),
                ErrorCode::Denied => ("out_of_grant", 5),
                ErrorCode::NotFound => ("not_found", 6),
                ErrorCode::Locked => ("locked", 3),
                ErrorCode::Internal => ("internal", 1),
            };
            fail(name, &message, exit)
        }
    }
}
