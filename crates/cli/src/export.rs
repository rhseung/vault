use std::fs::OpenOptions;
use std::io::{self, IsTerminal, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::process::ExitCode;

use serde_json::json;
use zeroize::Zeroizing;

use crate::client::Socket;
use crate::import::call;
use crate::output;

pub fn csv(path: Option<&str>, force: bool) -> ExitCode {
    let Ok(mut socket) = Socket::from_env() else {
        return output::fail("daemon_unavailable", "vaultd is not running", 1);
    };
    let mut value = match call(&mut socket, "export.csv", json!({})) {
        Ok(value) => value,
        Err(code) => return code,
    };
    let count = value["count"].as_u64().unwrap_or(0);
    let csv = Zeroizing::new(match value["csv"].take() {
        serde_json::Value::String(text) => text,
        _ => return output::fail("internal", "vaultd sent no CSV", 1),
    });
    let Some(path) = path else {
        if io::stdout().is_terminal() {
            return output::fail(
                "usage",
                "refusing to print passwords to the terminal; pass --output FILE",
                2,
            );
        }
        return match io::stdout().lock().write_all(csv.as_bytes()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        };
    };
    let mut options = OpenOptions::new();
    options.write(true).mode(0o600);
    if force {
        options.create(true).truncate(true);
    } else {
        options.create_new(true);
    }
    let written = options
        .open(path)
        .and_then(|mut file| file.write_all(csv.as_bytes()));
    if let Err(error) = written {
        return output::fail("io", &format!("cannot write {path}: {error}"), 1);
    }
    // 평문 파일이라 가져간 뒤 지우라고 알린다.
    let _ = writeln!(
        io::stderr(),
        "vault: {path} holds {count} passwords in plain text; delete it after importing"
    );
    output::print(&json!({ "path": path, "count": count }))
}
