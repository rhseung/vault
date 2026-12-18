use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;

use serde_json::{Value, json};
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

pub fn fail(code: &str, message: &str, exit: u8) -> ExitCode {
    let mut err = io::stderr().lock();
    let _ = if err.is_terminal() {
        writeln!(err, "vault: {message}")
    } else {
        writeln!(err, "{}", json!({ "code": code, "message": message }))
    };
    ExitCode::from(exit)
}

pub fn response(response: Response) -> ExitCode {
    match response {
        Response::Ok(value) => print(&value),
        Response::NeedsApproval { message, .. } => fail("approval_required", &message, 4),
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
