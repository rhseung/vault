use std::path::Path;
use std::process::ExitCode;

use serde_json::{Value, json};

use crate::client::Socket;
use crate::output;
use crate::project;
use crate::refs::Failure;

fn list(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

pub fn command(matches: &clap::ArgMatches) -> Result<ExitCode, Failure> {
    let arg = |m: &clap::ArgMatches, name: &str| m.get_one::<String>(name).cloned().unwrap_or_default();
    let mut socket = Socket::from_env().map_err(|_| Failure::Daemon)?;
    let out = match matches.subcommand() {
        Some(("add", sub)) => {
            let dir = Path::new(&arg(sub, "project")).to_path_buf();
            let found = project::find(&dir)?;
            let input = json!({
                "project": project::root(found.as_ref(), &dir),
                "agent": arg(sub, "agent"),
                "secrets": list(&arg(sub, "secrets")),
                "modes": list(&arg(sub, "mode")),
                "commands": sub.get_many::<String>("command").into_iter().flatten().collect::<Vec<_>>(),
                "for": arg(sub, "for"),
            });
            project::call(&mut socket, "daemon.grant.add", input)?
        }
        Some(("ls", _)) => project::call(&mut socket, "daemon.grant.list", json!({}))?,
        Some(("revoke", sub)) => project::call(
            &mut socket,
            "daemon.grant.revoke",
            json!({ "id": arg(sub, "id") }),
        )?,
        _ => Value::Null,
    };
    Ok(output::print(&out))
}
