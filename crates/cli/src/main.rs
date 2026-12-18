mod agent;
mod client;
mod commands;
mod config;
mod env;
mod grant;
mod mcp;
mod output;
mod project;
mod refs;
mod schema;
mod session;

use std::io;
use std::process::ExitCode;
use std::time::Duration;

use vault_core::registry;
use vault_core::wire::Request;

use crate::client::{Socket, Transport};
use crate::commands::InputError;

fn main() -> ExitCode {
    let matches = match commands::command().try_get_matches() {
        Ok(matches) => matches,
        Err(error) => {
            let _ = error.print();
            return ExitCode::from(if error.use_stderr() { 2 } else { 0 });
        }
    };
    match matches.subcommand() {
        Some(("schema", sub)) => match sub.get_one::<String>("op") {
            None => output::print(&registry::describe()),
            Some(id) => match registry::op(id) {
                Some(spec) => output::print(&registry::describe_op(spec)),
                None => output::fail("usage", &format!("no op `{id}`"), 2),
            },
        },
        Some(("mcp", sub)) => mcp(sub.get_flag("allow-get-secret")),
        Some(("set", sub)) => {
            let profile = project::profile(sub.get_one::<String>("profile").map(String::as_str));
            project::set(&project::SetOptions {
                name: sub.get_one::<String>("name").map_or("", String::as_str),
                profile: profile.as_deref(),
                if_absent: sub.get_flag("if-absent"),
                from_stdin: sub.get_flag("stdin"),
            })
            .unwrap_or_else(refs::Failure::exit)
        }
        Some(("env", sub)) => env_command(sub).unwrap_or_else(refs::Failure::exit),
        Some(("activate", sub)) => env::activate(arg(sub, "shell")).unwrap_or_else(refs::Failure::exit),
        Some(("deactivate", sub)) => env::deactivate(arg(sub, "shell")).unwrap_or_else(refs::Failure::exit),
        Some(("hook-env", sub)) => env::hook_env(arg(sub, "shell")).unwrap_or_else(refs::Failure::exit),
        Some(("docs", _)) => agent::docs(),
        Some(("agent", sub)) => match sub.subcommand() {
            Some(("setup", setup)) => agent::setup(arg(setup, "agent"), !setup.get_flag("no-grant"))
                .unwrap_or_else(refs::Failure::exit),
            Some(("hook", _)) => agent::hook(),
            _ => output::fail("usage", "unknown agent command", 2),
        },
        Some(("grant", sub)) => grant::command(sub).unwrap_or_else(refs::Failure::exit),
        Some(("status", _)) => session::status(),
        Some(("lock", _)) => session::lock(),
        Some(("unlock", sub)) => session::unlock(Duration::from_secs(
            sub.get_one::<u64>("timeout").copied().unwrap_or(60),
        )),
        Some(("read", sub)) => {
            let reference = sub.get_one::<String>("ref").map_or("", String::as_str);
            refs::read(reference, sub.get_flag("json"), !sub.get_flag("no-newline"))
                .unwrap_or_else(refs::Failure::exit)
        }
        Some(("run", sub)) => {
            let argv: Vec<String> = sub
                .get_many::<String>("command")
                .into_iter()
                .flatten()
                .cloned()
                .collect();
            let profile = project::profile(sub.get_one::<String>("profile").map(String::as_str));
            refs::run(&argv, !sub.get_flag("no-masking"), profile.as_deref())
                .unwrap_or_else(refs::Failure::exit)
        }
        Some(("inject", sub)) => refs::inject(
            sub.get_one::<String>("in").map(String::as_str),
            sub.get_one::<String>("out").map(String::as_str),
        )
        .unwrap_or_else(refs::Failure::exit),
        _ => run(&matches),
    }
}

fn arg<'a>(matches: &'a clap::ArgMatches, name: &str) -> &'a str {
    matches.get_one::<String>(name).map_or("", String::as_str)
}

fn env_command(matches: &clap::ArgMatches) -> Result<ExitCode, refs::Failure> {
    match matches.subcommand() {
        Some(("init", _)) => env::init(),
        Some(("import", sub)) => {
            let profile = project::profile(sub.get_one::<String>("profile").map(String::as_str));
            env::import(&env::ImportOptions {
                file: arg(sub, "file"),
                profile: profile.as_deref(),
                keep: sub.get_flag("keep"),
            })
        }
        Some(("diff", sub)) => env::diff(arg(sub, "left"), arg(sub, "right")),
        Some(("export", sub)) => {
            let profile = project::profile(sub.get_one::<String>("profile").map(String::as_str));
            env::export(
                profile.as_deref(),
                sub.get_one::<String>("fifo").map(String::as_str),
            )
        }
        _ => Err(refs::Failure::Usage("unknown env command".into())),
    }
}

fn mcp(allow_get_secret: bool) -> ExitCode {
    let Ok(socket) = Socket::from_env() else {
        return output::fail("usage", "set VAULT_SOCKET or HOME", 2);
    };
    match mcp::Server::new(socket)
        .allow_get_secret(allow_get_secret)
        .serve(io::stdin().lock(), io::stdout().lock())
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => output::fail("io", &error.to_string(), 1),
    }
}

fn run(matches: &clap::ArgMatches) -> ExitCode {
    let Some((id, leaf)) = commands::op_id(matches) else {
        return output::fail("usage", "unknown command", 2);
    };
    let Some(spec) = registry::op(&id) else {
        return output::fail("usage", &format!("no op `{id}`"), 2);
    };
    let input = match commands::input(spec, leaf) {
        Ok(input) => input,
        Err(InputError::Pair(name)) => return output::fail("usage", &format!("--{name} takes KEY=VALUE"), 2),
        Err(InputError::Json(name)) => return output::fail("usage", &format!("--{name} takes JSON"), 2),
        Err(InputError::Stdin) => return output::fail("usage", "stdin must be a JSON object", 2),
    };
    let request = Request {
        op: id,
        input,
        caller: client::caller(),
    };
    match Socket::from_env().and_then(|mut socket| socket.send(&request)) {
        Ok(response) => output::response(response),
        Err(_) => output::fail("daemon_unavailable", "vaultd is not running", 1),
    }
}
