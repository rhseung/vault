use std::io::{self, BufRead, IsTerminal, Write};
use std::path::Path;
use std::process::ExitCode;

use serde_json::{Value, json};
use vault_core::wire::{Request, Response};
use vault_import::{FORMATS, Format, ImportError, Source};
use zeroize::Zeroizing;

use crate::client::{self, Socket, Transport};
use crate::output;

pub struct Options<'a> {
    pub path: &'a str,
    pub format: Option<&'a str>,
    pub duplicates: &'a str,
    pub dry_run: bool,
    pub yes: bool,
    pub password_stdin: bool,
}

pub fn formats() -> ExitCode {
    let list: Vec<Value> = FORMATS
        .iter()
        .map(|f| json!({ "id": f.id, "name": f.name, "guide": f.guide }))
        .collect();
    let mut out = io::stdout().lock();
    if !out.is_terminal() {
        return output::print(&json!({ "formats": list }));
    }
    let written = FORMATS
        .iter()
        .try_for_each(|f| writeln!(out, "{}  {}\n  {}\n", f.id, f.name, f.guide));
    if written.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

pub fn run(options: &Options<'_>) -> ExitCode {
    // 가져오기 파일은 평문 시크릿이다. 읽은 바이트는 다 쓰면 지운다.
    #[allow(clippy::disallowed_methods)]
    let bytes = match std::fs::read(options.path) {
        Ok(bytes) => Zeroizing::new(bytes),
        Err(error) => return output::fail("not_found", &format!("cannot read {}: {error}", options.path), 6),
    };
    let name = Path::new(options.path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(options.path);
    let source = Source {
        name,
        bytes: &bytes,
        password: None,
    };
    let format = match options.format {
        Some(id) => match vault_import::format(id) {
            Some(format) => format,
            None => {
                return output::fail(
                    "usage",
                    &format!("unknown format {id}; see `vault import formats`"),
                    2,
                );
            }
        },
        None => match vault_import::detect(&source) {
            Some(format) => format,
            None => {
                return output::fail(
                    "usage",
                    "could not tell what kind of export this is; pass --format (see `vault import formats`)",
                    2,
                );
            }
        },
    };
    let parsed = match (format.parse)(&source) {
        Err(ImportError::NeedsPassword) => {
            let Some(password) = file_password(options.password_stdin) else {
                return output::fail(
                    "import_failed",
                    "this export needs its file password; pass it with --password-stdin",
                    2,
                );
            };
            (format.parse)(&Source {
                password: Some(&password),
                ..source
            })
        }
        other => other,
    };
    let parsed = match parsed {
        Ok(parsed) => parsed,
        Err(error) => return output::fail("import_failed", &error.to_string(), 1),
    };
    let skipped: Vec<Value> = parsed
        .skipped
        .iter()
        .map(|s| json!({ "title": s.title, "reason": s.reason }))
        .collect();
    let Ok(items) = serde_json::to_value(&parsed.items) else {
        return output::fail("internal", "could not encode the items", 1);
    };
    let Ok(mut socket) = Socket::from_env() else {
        return output::fail("daemon_unavailable", "vaultd is not running", 1);
    };
    let preview = match call(&mut socket, "import.preview", json!({ "items": items })) {
        Ok(preview) => preview,
        Err(code) => return code,
    };
    let terminal = io::stdout().is_terminal();
    if options.dry_run {
        let mut report = preview;
        report["format"] = json!(format.id);
        report["skipped"] = json!(skipped);
        return if terminal {
            print_preview(format, &report)
        } else {
            output::print(&report)
        };
    }
    if terminal && !options.yes {
        let mut report = preview.clone();
        report["skipped"] = json!(skipped);
        let _ = print_preview(format, &report);
        if !confirm("Import these items?") {
            return output::fail("cancelled", "nothing was imported", 1);
        }
    }
    let applied = match call(
        &mut socket,
        "import.apply",
        json!({ "items": items, "duplicates": options.duplicates }),
    ) {
        Ok(applied) => applied,
        Err(code) => return code,
    };
    report(format, options.path, &applied, &skipped)
}

fn report(format: &Format, path: &str, applied: &Value, skipped: &[Value]) -> ExitCode {
    let mut report = json!({
        "format": format.id,
        "created": applied["created"].as_array().map_or(0, Vec::len),
        "merged": applied["merged"].as_array().map_or(0, Vec::len),
        "unchanged": applied["unchanged"],
        "skipped_duplicates": applied["skipped"],
        "failed": applied["failed"],
        "skipped": skipped,
    });
    if format.plaintext {
        report["delete_file"] = json!(path);
    }
    if !io::stdout().is_terminal() {
        return output::print(&report);
    }
    let mut out = io::stdout().lock();
    let _ = writeln!(
        out,
        "{} created, {} merged, {} unchanged, {} duplicates skipped",
        report["created"], report["merged"], report["unchanged"], report["skipped_duplicates"]
    );
    for failed in applied["failed"].as_array().into_iter().flatten().chain(skipped) {
        let _ = writeln!(
            out,
            "not imported: {}  {}",
            failed["title"].as_str().unwrap_or_default(),
            failed["reason"].as_str().unwrap_or_default()
        );
    }
    if format.plaintext {
        let _ = writeln!(
            out,
            "{path} holds your secrets in plain text. Delete it, and empty the trash."
        );
    }
    ExitCode::SUCCESS
}

pub(crate) fn call(socket: &mut Socket, op: &str, input: Value) -> Result<Value, ExitCode> {
    let request = Request {
        op: op.into(),
        input,
        caller: client::caller(),
    };
    match socket.send(&request) {
        Ok(Response::Ok(value)) => Ok(value),
        Ok(other) => Err(output::response(other)),
        Err(_) => Err(output::fail("daemon_unavailable", "vaultd is not running", 1)),
    }
}

fn print_preview(format: &Format, report: &Value) -> ExitCode {
    let mut out = io::stdout().lock();
    let mut lines = vec![format!("{} items from {}", report["total"], format.name)];
    for (kind, count) in report["by_type"].as_object().into_iter().flatten() {
        lines.push(format!("  {kind}  {count}"));
    }
    for converted in report["converted"].as_array().into_iter().flatten() {
        lines.push(format!(
            "  {} → {}  {}",
            converted["from"].as_str().unwrap_or_default(),
            converted["to"].as_str().unwrap_or_default(),
            converted["count"]
        ));
    }
    let duplicates = report["duplicates"].as_array().map_or(0, Vec::len);
    if duplicates > 0 {
        lines.push(format!("{duplicates} already in Vault"));
    }
    for item in report["unsupported"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(report["skipped"].as_array().into_iter().flatten())
    {
        lines.push(format!(
            "not importable: {}  {}",
            item["title"].as_str().unwrap_or_default(),
            item["reason"].as_str().unwrap_or_default()
        ));
    }
    let written = lines.iter().try_for_each(|l| writeln!(out, "{l}"));
    if written.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn file_password(from_stdin: bool) -> Option<Zeroizing<String>> {
    if from_stdin {
        let mut line = Zeroizing::new(String::new());
        io::stdin().lock().read_line(&mut line).ok()?;
        let trimmed = Zeroizing::new(line.trim_end_matches(['\r', '\n']).to_owned());
        return Some(trimmed);
    }
    if !io::stdin().is_terminal() {
        return None;
    }
    rpassword::prompt_password("Export file password: ")
        .ok()
        .map(Zeroizing::new)
}

fn confirm(question: &str) -> bool {
    let mut err = io::stderr().lock();
    let _ = write!(err, "{question} [y/N] ");
    let _ = err.flush();
    let mut answer = String::new();
    io::stdin().lock().read_line(&mut answer).is_ok() && matches!(answer.trim(), "y" | "Y" | "yes")
}
