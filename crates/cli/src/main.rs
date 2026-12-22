mod agent;
mod audit;
mod browser;
mod client;
mod commands;
mod config;
mod discover;
mod doctor;
mod env;
mod export;
mod generate;
mod grant;
mod import;
mod login;
mod mcp;
mod output;
mod plugin;
mod project;
mod providers;
mod proxy;
mod refs;
mod runtime;
mod scan;
mod schema;
mod sealed;
mod session;
mod ssh;
mod sudo;

use std::io::{self, IsTerminal};
use std::process::ExitCode;
use std::time::Duration;

use vault_core::registry;
use vault_core::wire::Request;

use crate::client::{Socket, Transport};
use crate::commands::InputError;

fn main() -> ExitCode {
    if sudo::is_askpass(&std::env::args().collect::<Vec<_>>()) {
        return sudo::askpass();
    }
    let matches = match parse_args() {
        Ok(matches) => matches,
        Err(code) => return code,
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
        Some(("docs", sub)) => agent::docs(arg(sub, "topic")),
        Some((name @ ("cli" | "commands" | "approval" | "request"), sub)) => discovery(name, sub),
        Some(("import", sub)) if matches!(sub.subcommand_name(), Some("file" | "formats")) => {
            import_command(sub)
        }
        Some(("export", sub)) if sub.subcommand_name() == Some("csv") => export_command(sub),
        Some(("audit", sub)) => audit::run(&audit::Options {
            since: sub.get_one::<String>("since").map(String::as_str),
            agent: sub.get_one::<String>("agent").map(String::as_str),
            op: sub.get_one::<String>("op").map(String::as_str),
            limit: sub.get_one::<usize>("limit").copied().unwrap_or(100),
        }),
        Some(("generate", sub)) => generate_command(sub),
        Some(("agent", sub)) => match sub.subcommand() {
            Some(("setup", setup)) => agent::setup(arg(setup, "agent"), !setup.get_flag("no-grant"))
                .unwrap_or_else(refs::Failure::exit),
            Some(("hook", _)) => agent::hook(),
            _ => output::fail("usage", "unknown agent command", 2),
        },
        Some(("browser", sub)) => browser_command(sub),
        Some(("grant", sub)) => grant::command(sub).unwrap_or_else(refs::Failure::exit),
        Some(("proxy", sub)) => proxy_command(sub),
        Some(("ssh", sub)) => ssh_command(sub),
        Some(("plugin", sub)) => plugin::command(sub).unwrap_or_else(refs::Failure::exit),
        Some(("lease", sub)) => providers::lease_command(sub),
        Some(("login", sub)) => login_command(sub),
        Some(("scan", sub)) => scan_command(sub),
        Some(("status", _)) => session::status(),
        Some(("doctor", _)) => doctor::run(),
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
        Some(("sudo", sub)) => sudo::command(sub),
        Some(("inject", sub)) => refs::inject(
            sub.get_one::<String>("in").map(String::as_str),
            sub.get_one::<String>("out").map(String::as_str),
        )
        .unwrap_or_else(refs::Failure::exit),
        _ => run(&matches),
    }
}

fn parse_args() -> Result<clap::ArgMatches, ExitCode> {
    match commands::command().try_get_matches() {
        Ok(matches) => Ok(matches),
        Err(error) if !error.use_stderr() => {
            let _ = error.print();
            Err(ExitCode::SUCCESS)
        }
        Err(error) if io::stderr().is_terminal() => {
            let _ = error.print();
            Err(ExitCode::from(2))
        }
        Err(error) => {
            let rendered = error.render().to_string();
            let message = rendered
                .lines()
                .next()
                .unwrap_or_default()
                .trim_start_matches("error: ");
            let mut body = output::error_body("usage", message);
            if let Some(similar) = rendered.lines().find(|l| l.contains("similar")) {
                body.insert("suggestion".into(), similar.trim().into());
            }
            Err(output::fail_with(&body, 2))
        }
    }
}

fn proxy_command(matches: &clap::ArgMatches) -> ExitCode {
    let Some(("run", run)) = matches.subcommand() else {
        return output::fail("usage", "unknown proxy command", 2);
    };
    let argv: Vec<String> = run
        .get_many::<String>("command")
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    let profile = project::profile(run.get_one::<String>("profile").map(String::as_str));
    proxy::run(&argv, run.get_flag("sandbox"), profile.as_deref()).unwrap_or_else(refs::Failure::exit)
}

fn ssh_command(matches: &clap::ArgMatches) -> ExitCode {
    match matches.subcommand() {
        Some(("agent", sub)) => ssh::agent(sub.get_one::<String>("socket").map(String::as_str)),
        Some(("list", _)) => ssh::list(),
        Some(("import", sub)) => ssh::import(
            arg(sub, "file"),
            sub.get_one::<String>("title").map(String::as_str),
            sub.get_flag("keep"),
        ),
        Some(("git-setup", sub)) => ssh::git_setup(arg(sub, "item"), sub.get_flag("local")),
        _ => return output::fail("usage", "unknown ssh command", 2),
    }
    .unwrap_or_else(refs::Failure::exit)
}

fn login_command(matches: &clap::ArgMatches) -> ExitCode {
    let Ok(mut socket) = Socket::from_env() else {
        return refs::Failure::Daemon.exit();
    };
    let options = login::Options {
        cdp: arg(matches, "cdp"),
        site: matches.get_one::<String>("site").map(String::as_str),
        item: matches.get_one::<String>("item").map(String::as_str),
    };
    match login::login(&mut socket, &client::caller(), &options) {
        Ok(out) => output::print(&out),
        Err(message) => output::fail("login", &message, 1),
    }
}

fn scan_command(matches: &clap::ArgMatches) -> ExitCode {
    if matches.get_flag("install-hook") {
        return std::env::current_dir()
            .map_err(refs::Failure::Io)
            .and_then(|cwd| scan::install_hook(&cwd))
            .unwrap_or_else(refs::Failure::exit);
    }
    scan::run(&scan::Options {
        paths: matches
            .get_many::<String>("paths")
            .into_iter()
            .flatten()
            .map(String::as_str)
            .collect(),
        staged: matches.get_flag("staged"),
        home: matches.get_flag("home"),
    })
    .unwrap_or_else(refs::Failure::exit)
}

fn arg<'a>(matches: &'a clap::ArgMatches, name: &str) -> &'a str {
    matches.get_one::<String>(name).map_or("", String::as_str)
}

fn discovery(name: &str, matches: &clap::ArgMatches) -> ExitCode {
    match (name, matches.subcommand()) {
        ("cli", Some(("search", search))) => {
            let query: Vec<&str> = search
                .get_many::<String>("query")
                .into_iter()
                .flatten()
                .map(String::as_str)
                .collect();
            output::print(&discover::search(&query.join(" "), 5))
        }
        ("commands", _) => output::print(&discover::tree()),
        ("request", _) => session::request_secret(
            arg(matches, "name"),
            matches.get_one::<String>("description").map(String::as_str),
        ),
        ("approval", Some(("wait", wait))) => session::wait_approval(
            arg(wait, "id"),
            Duration::from_secs(wait.get_one::<u64>("timeout").copied().unwrap_or(120)),
        ),
        _ => output::fail("usage", "unknown command", 2),
    }
}

fn browser_names(sub: &clap::ArgMatches) -> Vec<&str> {
    sub.get_many::<String>("browser")
        .map_or_default(|values| values.map(String::as_str).collect())
}

fn browser_command(matches: &clap::ArgMatches) -> ExitCode {
    match matches.subcommand() {
        Some(("install", sub)) => browser::install(&browser::Options {
            browsers: browser_names(sub),
            host: sub.get_one::<String>("host").map(String::as_str),
            extension_id: sub.get_one::<String>("extension-id").map(String::as_str),
        }),
        Some(("uninstall", sub)) => browser::uninstall(&browser_names(sub)),
        _ => browser::status(),
    }
}

fn generate_command(sub: &clap::ArgMatches) -> ExitCode {
    generate::run(&generate::Options {
        rules: sub.get_one::<String>("rules").map(String::as_str),
        site: sub.get_one::<String>("site").map(String::as_str),
        length: sub.get_one::<usize>("length").copied(),
        words: sub.get_one::<usize>("words").copied(),
        pin: sub.get_one::<usize>("pin").copied(),
        no_ambiguous: sub.get_flag("no-ambiguous"),
        json: sub.get_flag("json"),
        no_newline: sub.get_flag("no-newline"),
    })
}

fn export_command(matches: &clap::ArgMatches) -> ExitCode {
    let csv = matches.subcommand_matches("csv");
    export::csv(
        csv.and_then(|m| m.get_one::<String>("output"))
            .map(String::as_str),
        csv.is_some_and(|m| m.get_flag("force")),
    )
}

fn import_command(matches: &clap::ArgMatches) -> ExitCode {
    match matches.subcommand() {
        Some(("file", file)) => import::run(&import::Options {
            path: arg(file, "path"),
            format: file.get_one::<String>("format").map(String::as_str),
            duplicates: arg(file, "duplicates"),
            dry_run: file.get_flag(commands::DRY_RUN),
            yes: file.get_flag("yes"),
            password_stdin: file.get_flag("password-stdin"),
        }),
        _ => import::formats(),
    }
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
        Some(("seal", sub)) => {
            let profile = project::profile(sub.get_one::<String>("profile").map(String::as_str));
            let names: Vec<String> = sub
                .get_many::<String>("names")
                .into_iter()
                .flatten()
                .cloned()
                .collect();
            sealed::seal_command(&names, sub.get_flag("all"), profile.as_deref())
        }
        Some(("reseal", _)) => sealed::reseal(),
        Some(("mount", sub)) => {
            let profile = project::profile(sub.get_one::<String>("profile").map(String::as_str));
            env::mount(profile.as_deref(), arg(sub, "path"))
        }
        Some(("recipients", sub)) => match sub.subcommand() {
            Some(("add", add)) => sealed::recipients_add(&sealed::AddOptions {
                name: arg(add, "name"),
                key: add.get_one::<String>("key").map(String::as_str),
                github: add.get_one::<String>("github").map(String::as_str),
            }),
            Some(("rm", rm)) => sealed::recipients_rm(arg(rm, "name")),
            _ => sealed::recipients_ls(),
        },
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
    let dry_run = leaf.try_get_one::<bool>(commands::DRY_RUN).ok().flatten() == Some(&true);
    let force = leaf.try_get_one::<bool>(commands::FORCE).ok().flatten() == Some(&true);
    if spec.access == registry::Access::Destroy && !force && !dry_run {
        return output::fail(
            "force_required",
            &format!("{id} deletes or overwrites; nothing changed"),
            2,
        );
    }
    let reveal = leaf.try_get_one::<bool>(commands::REVEAL).ok().flatten() == Some(&true);
    let (id, input) = if reveal {
        ("item.reveal".to_owned(), input)
    } else {
        (id, input)
    };
    let request = if dry_run {
        Request {
            op: "daemon.dry-run".into(),
            input: serde_json::json!({ "op": id, "input": input }),
            caller: client::caller(),
        }
    } else {
        Request {
            op: id,
            input,
            caller: client::caller(),
        }
    };
    match Socket::from_env().and_then(|mut socket| socket.send(&request)) {
        Ok(response) => output::response(response),
        Err(_) => output::fail("daemon_unavailable", "vaultd is not running", 1),
    }
}
