use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use vault_core::grants::grant;
use vault_core::wire::{Request, Response};

use crate::client::{self, Socket, Transport};
use crate::output;

#[derive(Debug, Default)]
pub struct Options<'a> {
    pub since: Option<&'a str>,
    pub agent: Option<&'a str>,
    pub op: Option<&'a str>,
    pub limit: usize,
}

pub fn run(options: &Options<'_>) -> ExitCode {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    let since_ms = match options.since.map(grant::parse_duration) {
        None => None,
        Some(Some(Some(ms))) => Some(now_ms.saturating_sub(ms)),
        Some(_) => return output::fail("usage", "--since takes 30m, 12h, 7d or 2w", 2),
    };
    let request = Request {
        op: "daemon.audit".into(),
        input: json!({ "since_ms": since_ms, "agent": options.agent, "op": options.op, "limit": options.limit }),
        caller: client::caller(),
    };
    let response = match Socket::from_env().and_then(|mut socket| socket.send(&request)) {
        Ok(Response::Ok(value)) => value,
        Ok(other) => return output::response(other),
        Err(_) => return output::fail("daemon_unavailable", "vaultd is not running", 1),
    };
    let entries = response
        .get("entries")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out = io::stdout().lock();
    let result = if out.is_terminal() {
        entries.iter().try_for_each(|e| writeln!(out, "{}", line(e)))
    } else {
        entries.iter().try_for_each(|e| writeln!(out, "{e}"))
    };
    if result.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn line(entry: &Value) -> String {
    let text = |key: &str| entry.get(key).and_then(Value::as_str).unwrap_or_default();
    let at = entry.get("at_ms").and_then(Value::as_u64).unwrap_or_default();
    let who = entry.get("agent").and_then(Value::as_str).unwrap_or("you");
    let detail = entry.get("detail").and_then(Value::as_object);
    let mut what = Vec::new();
    if let Some(detail) = detail {
        for key in [
            "command", "secrets", "id", "item", "ref", "name", "agent", "project",
        ] {
            match detail.get(key) {
                Some(Value::String(s)) => what.push(s.clone()),
                Some(Value::Array(list)) => what.push(
                    list.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
                _ => {}
            }
        }
    }
    format!(
        "{}  {who}  {}  {}  {}",
        utc(at),
        text("op"),
        text("outcome"),
        what.join("  ")
    )
}

// 날짜 라이브러리 없이 UTC로 찍는다(Howard Hinnant의 civil_from_days).
fn utc(ms: u64) -> String {
    let secs = ms / 1000;
    let days = i64::try_from(secs / 86_400).unwrap_or_default();
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{line, utc};

    #[test]
    fn prints_readable_lines() {
        assert_eq!(utc(0), "1970-01-01 00:00:00Z");
        assert_eq!(utc(1_797_638_400_000), "2026-12-19 00:00:00Z");
        let entry = json!({ "at_ms": 0, "agent": "claude-code", "op": "daemon.use", "outcome": "ok",
            "detail": { "command": "pnpm dev", "secrets": ["A", "B"] } });
        assert_eq!(
            line(&entry),
            "1970-01-01 00:00:00Z  claude-code  daemon.use  ok  pnpm dev  A, B"
        );
    }
}
