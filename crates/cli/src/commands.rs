use std::collections::BTreeMap;
use std::io::{self, IsTerminal, Read};

use clap::{Arg, ArgAction, ArgMatches, Command};
use serde_json::Value;
use vault_core::registry::{self, Access, OpSpec};

use crate::schema::{self, Property, Shape};

pub const DRY_RUN: &str = "dry-run";
pub const FORCE: &str = "force";
pub const REVEAL: &str = "reveal";

pub fn command() -> Command {
    let root = Command::new("vault")
        .about("Secrets for people and agents")
        .version(env!("CARGO_PKG_VERSION"))
        .subcommand_required(true)
        .after_help("Find a command for what you want to do: vault cli search \"<what you want>\"")
        .subcommands(discovery_commands())
        .subcommand(
            Command::new("schema")
                .about("Print the input and output JSON Schema of one op, or every op")
                .arg(Arg::new("op")),
        )
        .subcommand(
            Command::new("mcp")
                .about("Serve the ops as MCP tools over stdio")
                .arg(
                    Arg::new("allow-get-secret")
                        .long("allow-get-secret")
                        .action(ArgAction::SetTrue),
                ),
        )
        .subcommand(grant_command())
        .subcommand(proxy_command())
        .subcommand(ssh_command())
        .subcommand(plugin_command())
        .subcommand(lease_command())
        .subcommand(login_command())
        .subcommand(browser_command())
        .subcommand(
            Command::new("docs")
                .about("Print built-in docs: agent (the guide vault agent setup installs), grant, policy, vault-toml, exit-codes")
                .arg(Arg::new("topic").default_value("agent")),
        )
        .subcommand(agent_command())
        .subcommand(scan_command())
        .subcommand(
            Command::new("read")
                .about("Print the value a vault:// reference points to")
                .arg(Arg::new("ref").required(true))
                .arg(Arg::new("json").long("json").action(ArgAction::SetTrue))
                .arg(
                    Arg::new("no-newline")
                        .short('n')
                        .long("no-newline")
                        .action(ArgAction::SetTrue),
                ),
        )
        .subcommand(
            Command::new("run")
                .about("Run a command with vault:// environment variables resolved, masking their values in its output")
                .arg(Arg::new("no-masking").long("no-masking").action(ArgAction::SetTrue))
                .arg(Arg::new("profile").short('p').long("profile"))
                .arg(
                    Arg::new("command")
                        .required(true)
                        .num_args(1..)
                        .last(true)
                        .value_name("COMMAND"),
                ),
        )
        .subcommand(
            Command::new("sudo")
                .about("Run a command with sudo, typing the Mac password from the login linked to sudo")
                .arg(Arg::new("item").long("item").value_name("ITEM").help("Link this login to sudo first"))
                .arg(
                    Arg::new("command")
                        .required(true)
                        .num_args(1..)
                        .last(true)
                        .value_name("COMMAND"),
                ),
        )
        .subcommand(
            Command::new("inject")
                .about("Fill {{ vault://... }} slots in a template")
                .arg(Arg::new("in").short('i').long("in"))
                .arg(Arg::new("out").short('o').long("out")),
        )
        .subcommand(
            Command::new("set")
                .about("Store a secret in Vault and reference it from vault.toml; the value comes from a hidden prompt or stdin")
                .arg(Arg::new("name").required(true))
                .arg(Arg::new("profile").short('p').long("profile"))
                .arg(Arg::new("if-absent").long("if-absent").action(ArgAction::SetTrue))
                .arg(Arg::new("stdin").long("stdin").action(ArgAction::SetTrue)),
        )
        .subcommands(env_commands())
        .subcommands(health_commands())
        .subcommand(Command::new("lock").about("Lock vaultd now"))
        .subcommand(
            Command::new("unlock")
                .about("Ask Vault to unlock with Touch ID and wait for it")
                .arg(
                    Arg::new("timeout")
                        .long("timeout")
                        .value_name("SECONDS")
                        .value_parser(clap::value_parser!(u64))
                        .default_value("60"),
                ),
        );

    op_groups(root)
}

fn op_groups(mut root: Command) -> Command {
    let mut groups: BTreeMap<&str, Vec<&'static OpSpec>> = BTreeMap::new();
    for spec in registry::ops() {
        if let Some((group, _)) = spec.id.split_once('.') {
            groups.entry(group).or_default().push(spec);
        }
    }
    for (group, specs) in groups {
        let mut sub = Command::new(group.to_owned()).subcommand_required(true);
        if group == "import" {
            sub = sub.subcommands(import_commands());
        }
        for spec in specs {
            sub = sub.subcommand(if spec.id == "export.csv" {
                export_csv_command(spec)
            } else {
                op_command(spec)
            });
        }
        root = root.subcommand(sub);
    }
    root
}

fn op_command(spec: &OpSpec) -> Command {
    let name = spec.id.rsplit('.').next().unwrap_or(spec.id).to_owned();
    let input = (spec.input_schema)().to_value();
    let mut command = Command::new(name).about(spec.summary);
    if spec.id == "item.get" {
        command = command.arg(
            Arg::new(REVEAL)
                .long(REVEAL)
                .action(ArgAction::SetTrue)
                .help("Include concealed values (people only)"),
        );
    }
    if matches!(spec.access, Access::Write | Access::Destroy) {
        command = command.arg(
            Arg::new(DRY_RUN)
                .long(DRY_RUN)
                .action(ArgAction::SetTrue)
                .help("Show what would change without changing it"),
        );
    }
    if spec.access == Access::Destroy {
        command = command.arg(
            Arg::new(FORCE)
                .long(FORCE)
                .action(ArgAction::SetTrue)
                .help("Delete or overwrite; without it nothing changes"),
        );
    }
    for prop in schema::properties(&input).into_iter().filter(|p| !p.secret) {
        let arg = Arg::new(prop.name.clone()).long(prop.name.replace('_', "-"));
        command = command.arg(match prop.shape {
            Shape::Flag => arg.action(ArgAction::SetTrue),
            Shape::Pairs => arg
                .action(ArgAction::Append)
                .value_name("KEY=VALUE")
                .required(prop.required),
            Shape::Text | Shape::Json => arg.required(prop.required),
        });
    }
    command
}

pub fn op_id(matches: &ArgMatches) -> Option<(String, &ArgMatches)> {
    let (group, sub) = matches.subcommand()?;
    let (name, leaf) = sub.subcommand()?;
    Some((format!("{group}.{name}"), leaf))
}

#[derive(Debug)]
pub enum InputError {
    Pair(String),
    Json(String),
    Stdin,
}

pub fn input(spec: &OpSpec, matches: &ArgMatches) -> Result<Value, InputError> {
    let props = schema::properties(&(spec.input_schema)().to_value());
    let mut entries = Vec::new();
    for prop in props.iter().filter(|p| !p.secret) {
        if let Some(value) = flag_value(prop, matches)? {
            entries.push((prop.name.clone(), value));
        }
    }
    if props.iter().any(|p| p.secret) && !io::stdin().is_terminal() {
        entries.extend(secret_values(&props)?);
    }
    Ok(schema::object(entries))
}

fn flag_value(prop: &Property, matches: &ArgMatches) -> Result<Option<Value>, InputError> {
    let id = prop.name.as_str();
    Ok(match prop.shape {
        Shape::Flag => matches.get_flag(id).then_some(Value::Bool(true)),
        Shape::Text => matches.get_one::<String>(id).map(|v| Value::String(v.clone())),
        Shape::Json => match matches.get_one::<String>(id) {
            Some(raw) => Some(serde_json::from_str(raw).map_err(|_| InputError::Json(prop.name.clone()))?),
            None => None,
        },
        Shape::Pairs => match matches.get_many::<String>(id) {
            Some(pairs) => Some(schema::object(
                pairs
                    .map(|pair| match pair.split_once('=') {
                        Some((k, v)) => Ok((k.to_owned(), Value::String(v.to_owned()))),
                        None => Err(InputError::Pair(prop.name.clone())),
                    })
                    .collect::<Result<Vec<_>, _>>()?,
            )),
            None => None,
        },
    })
}

fn secret_values(props: &[Property]) -> Result<Vec<(String, Value)>, InputError> {
    let mut raw = String::new();
    io::stdin()
        .read_to_string(&mut raw)
        .map_err(|_| InputError::Stdin)?;
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    let Value::Object(object) = serde_json::from_str(&raw).map_err(|_| InputError::Stdin)? else {
        return Err(InputError::Stdin);
    };
    Ok(object
        .into_iter()
        .filter(|(key, _)| props.iter().any(|p| p.secret && &p.name == key))
        .collect())
}

fn export_csv_command(spec: &OpSpec) -> Command {
    Command::new("csv")
        .about(spec.summary)
        .arg(
            Arg::new("output")
                .short('o')
                .long("output")
                .value_name("FILE")
                .help("written with mode 600; stdout when left out and not a terminal"),
        )
        .arg(
            Arg::new("force")
                .long("force")
                .action(ArgAction::SetTrue)
                .help("overwrite FILE"),
        )
}

fn import_commands() -> [Command; 2] {
    [
        Command::new("file")
            .about("Import an export file: preview, merge duplicates, then report")
            .arg(Arg::new("path").required(true))
            .arg(
                Arg::new("format")
                    .long("format")
                    .help("see `vault import formats`; detected when left out"),
            )
            .arg(
                Arg::new("duplicates")
                    .long("duplicates")
                    .value_parser(["merge", "skip", "keep"])
                    .default_value("merge"),
            )
            .arg(Arg::new(DRY_RUN).long(DRY_RUN).action(ArgAction::SetTrue))
            .arg(Arg::new("yes").short('y').long("yes").action(ArgAction::SetTrue))
            .arg(
                Arg::new("password-stdin")
                    .long("password-stdin")
                    .help("read the export file's password from stdin")
                    .action(ArgAction::SetTrue),
            ),
        Command::new("formats").about("List the export files Vault can read and how to make them"),
    ]
}

fn discovery_commands() -> [Command; 6] {
    [
        Command::new("audit")
            .about("Show who used which secrets and when; values are never logged")
            .arg(Arg::new("since").long("since").help("30m, 12h, 7d, 2w"))
            .arg(Arg::new("agent").long("agent"))
            .arg(Arg::new("op").long("op"))
            .arg(
                Arg::new("limit")
                    .long("limit")
                    .value_parser(clap::value_parser!(usize))
                    .default_value("100"),
            ),
        Command::new("generate")
            .about("Generate a password: random by default, or from passwordrules, words or a PIN")
            .arg(
                Arg::new("rules")
                    .long("rules")
                    .help("Apple passwordrules, e.g. \"minlength: 8; required: upper; allowed: [!@#]\""),
            )
            .arg(
                Arg::new("site")
                    .long("site")
                    .value_name("HOST")
                    .conflicts_with("rules")
                    .help("Use the site's known password rules"),
            )
            .arg(
                Arg::new("length")
                    .long("length")
                    .value_parser(clap::value_parser!(usize)),
            )
            .arg(
                Arg::new("words")
                    .long("words")
                    .value_parser(clap::value_parser!(usize))
                    .conflicts_with_all(["rules", "pin"]),
            )
            .arg(
                Arg::new("pin")
                    .long("pin")
                    .value_name("DIGITS")
                    .value_parser(clap::value_parser!(usize))
                    .conflicts_with("rules"),
            )
            .arg(
                Arg::new("no-ambiguous")
                    .long("no-ambiguous")
                    .action(ArgAction::SetTrue)
                    .help("Leave out 0 O 1 l I and quotes"),
            )
            .arg(Arg::new("json").long("json").action(ArgAction::SetTrue))
            .arg(
                Arg::new("no-newline")
                    .short('n')
                    .long("no-newline")
                    .action(ArgAction::SetTrue),
            ),
        Command::new("request")
            .about("Ask the person to add a missing secret in Vault; you only learn that it was saved")
            .arg(Arg::new("name").required(true))
            .arg(Arg::new("description").long("description")),
        Command::new("cli")
            .about("Find commands by what they do")
            .subcommand_required(true)
            .subcommand(
                Command::new("search")
                    .about("List the five commands that best match a task, as JSON")
                    .arg(Arg::new("query").required(true).num_args(1..)),
            ),
        Command::new("commands")
            .about("Print every command with its arguments as JSON")
            .arg(Arg::new("json").long("json").action(ArgAction::SetTrue)),
        Command::new("approval")
            .about("Wait for the person to answer a request in Vault")
            .subcommand_required(true)
            .subcommand(
                Command::new("wait")
                    .about("Wait for an approval_id to be approved or denied")
                    .arg(Arg::new("id").required(true))
                    .arg(
                        Arg::new("timeout")
                            .long("timeout")
                            .value_name("SECONDS")
                            .value_parser(clap::value_parser!(u64))
                            .default_value("120"),
                    ),
            ),
    ]
}

fn env_commands() -> [Command; 4] {
    let profile = || Arg::new("profile").short('p').long("profile");
    let shell_flag = || Arg::new("shell").long("shell").default_value("zsh");
    [
        Command::new("env")
            .about("Project secrets in vault.toml")
            .subcommand_required(true)
            .subcommand(Command::new("init").about("Create vault.toml here"))
            .subcommand(
                Command::new("import")
                    .about("Move a .env file into Vault and vault.toml, then delete it")
                    .arg(Arg::new("file").default_value(".env"))
                    .arg(profile())
                    .arg(Arg::new("keep").long("keep").action(ArgAction::SetTrue)),
            )
            .subcommand(
                Command::new("seal")
                    .about("Encrypt Vault values into vault.toml for teammates and CI without Vault")
                    .arg(Arg::new("names").num_args(0..))
                    .arg(Arg::new("all").long("all").action(ArgAction::SetTrue))
                    .arg(profile()),
            )
            .subcommand(
                Command::new("mount")
                    .about("Put a named pipe where .env goes and hand out values only when it is read")
                    .arg(Arg::new("path").long("path").default_value(".env"))
                    .arg(profile()),
            )
            .subcommand(
                Command::new("reseal")
                    .about("Encrypt every sealed value again for the current recipients and values"),
            )
            .subcommand(
                Command::new("recipients")
                    .about("People who can open sealed values")
                    .subcommand(
                        Command::new("add")
                            .about(
                                "Add someone by GitHub name, key, or `me` for your own age key, then reseal",
                            )
                            .arg(Arg::new("name").required(true))
                            .arg(Arg::new("key").long("key"))
                            .arg(Arg::new("github").long("github")),
                    )
                    .subcommand(
                        Command::new("rm")
                            .about("Remove someone, reseal, and list values to rotate")
                            .arg(Arg::new("name").required(true)),
                    )
                    .subcommand(Command::new("ls").about("List recipients")),
            )
            .subcommand(
                Command::new("diff")
                    .about("Compare two profiles without printing values")
                    .arg(Arg::new("left").required(true))
                    .arg(Arg::new("right").required(true)),
            )
            .subcommand(
                Command::new("export")
                    .about("Print the profile as a dotenv file, or serve it once through a named pipe")
                    .arg(Arg::new("dotenv").long("dotenv").action(ArgAction::SetTrue))
                    .arg(profile())
                    .arg(Arg::new("fifo").short('o').long("fifo")),
            ),
        Command::new("activate")
            .about("Print the shell hook that loads vault.toml on cd")
            .arg(Arg::new("shell").required(true)),
        Command::new("deactivate")
            .about("Print the shell code that unloads the hook and its keys")
            .arg(shell_flag()),
        Command::new("hook-env").hide(true).arg(shell_flag()),
    ]
}

fn agent_command() -> Command {
    Command::new("agent")
        .about("Connect a coding agent to this project's secrets")
        .subcommand_required(true)
        .subcommand(
            Command::new("setup")
                .about("Register MCP, the skill, the hook and context for claude-code, codex or cursor")
                .arg(Arg::new("agent").required(true))
                .arg(Arg::new("no-grant").long("no-grant").action(ArgAction::SetTrue)),
        )
        .subcommand(Command::new("hook").hide(true))
}

fn browser_command() -> Command {
    let browsers = || {
        Arg::new("browser")
            .long("browser")
            .action(ArgAction::Append)
            .help("chrome, chrome-beta, chrome-canary, chromium, brave, edge, arc, vivaldi, firefox. Default: every one installed")
    };
    Command::new("browser")
        .about("Connect the browser extension to the Vault app")
        .subcommand_required(true)
        .subcommand(
            Command::new("install")
                .about("Register the native messaging host with browsers")
                .arg(browsers())
                .arg(
                    Arg::new("host")
                        .long("host")
                        .help("Path of vault-native-host. Default: next to vault"),
                )
                .arg(
                    Arg::new("extension-id")
                        .long("extension-id")
                        .help("Allow an unpacked build with another id"),
                ),
        )
        .subcommand(
            Command::new("uninstall")
                .about("Remove the native messaging host")
                .arg(browsers()),
        )
        .subcommand(Command::new("status").about("Show which browsers can reach the Vault app"))
}

fn proxy_command() -> Command {
    Command::new("proxy")
        .about("Run an agent with fake values; vaultd swaps in the real ones on allowed hosts")
        .subcommand_required(true)
        .subcommand(
            Command::new("run")
                .about("Run a command behind the injection proxy from vault.toml [proxy]")
                .arg(
                    Arg::new("sandbox")
                        .long("sandbox")
                        .help("macOS: block other network and private folders with sandbox-exec")
                        .action(ArgAction::SetTrue),
                )
                .arg(Arg::new("profile").short('p').long("profile"))
                .arg(
                    Arg::new("command")
                        .required(true)
                        .num_args(1..)
                        .last(true)
                        .value_name("COMMAND"),
                ),
        )
}

fn ssh_command() -> Command {
    Command::new("ssh")
        .about("Serve SSH keys from Vault and sign Git commits with them")
        .subcommand_required(true)
        .subcommand(
            Command::new("agent")
                .about("Run the SSH agent; each signature asks for Touch ID in Vault")
                .arg(Arg::new("socket").long("socket").value_name("PATH")),
        )
        .subcommand(Command::new("list").about("List SSH key items and their public keys"))
        .subcommand(
            Command::new("import")
                .about("Move an SSH private key file into Vault, then delete the file")
                .arg(Arg::new("file").required(true).value_name("FILE"))
                .arg(Arg::new("title").long("title"))
                .arg(
                    Arg::new("keep")
                        .long("keep")
                        .help("Leave the key file on disk")
                        .action(ArgAction::SetTrue),
                ),
        )
        .subcommand(
            Command::new("git-setup")
                .about("Make Git sign commits and tags with an SSH key item through the agent")
                .arg(Arg::new("item").required(true).value_name("ITEM"))
                .arg(
                    Arg::new("local")
                        .long("local")
                        .help("Only this repository instead of the global Git config")
                        .action(ArgAction::SetTrue),
                ),
        )
}

fn plugin_command() -> Command {
    Command::new("plugin")
        .about("Give CLI tools like gh and aws their tokens from Vault")
        .subcommand_required(true)
        .subcommand(
            Command::new("list")
                .visible_alias("ls")
                .about("List shell plugins and this project's provider and lease plugins"),
        )
        .subcommand(
            Command::new("add")
                .about("Set up a shell plugin, or add a Lua plugin from owner/repo#tag to vault.toml")
                .arg(Arg::new("plugin").required(true).value_name("PLUGIN"))
                .arg(
                    Arg::new("name")
                        .long("name")
                        .value_name("NAME")
                        .help("Name in [plugins]"),
                )
                .arg(
                    Arg::new("item")
                        .long("item")
                        .value_name("vault://VAULT/ITEM")
                        .help("The item that holds the tool's credentials"),
                )
                .arg(
                    Arg::new("env")
                        .long("env")
                        .value_name("NAME=REF")
                        .action(ArgAction::Append)
                        .help("Take one value from another field or item"),
                ),
        )
        .subcommand(
            Command::new("remove")
                .about("Stop wrapping a tool")
                .arg(Arg::new("plugin").required(true).value_name("PLUGIN")),
        )
        .subcommand(
            Command::new("link")
                .about("Add a local Lua plugin to vault.toml")
                .arg(Arg::new("path").required(true).value_name("PATH"))
                .arg(Arg::new("name").long("name").value_name("NAME")),
        )
        .subcommand(Command::new("fetch").about("Download the git plugins pinned in vault.toml"))
        .subcommand(
            Command::new("test")
                .about("Check a provider, or mint and revoke a lease once")
                .arg(Arg::new("name").required(true).value_name("PROVIDER|LEASE")),
        )
        .subcommand(
            Command::new("put")
                .about("Store the value on stdin in a provider")
                .arg(Arg::new("provider").required(true))
                .arg(Arg::new("key").required(true)),
        )
        .subcommand(
            Command::new("encrypt")
                .about("Encrypt the value on stdin with a provider")
                .arg(Arg::new("provider").required(true)),
        )
        .subcommand(
            Command::new("run")
                .about("Run a tool with its credentials from Vault")
                .arg(Arg::new("plugin").required(true).value_name("PLUGIN"))
                .arg(Arg::new("command").num_args(0..).last(true).value_name("ARGS")),
        )
}

fn lease_command() -> Command {
    Command::new("lease")
        .about("Short-lived tokens minted for `vault run`")
        .subcommand_required(true)
        .subcommand(Command::new("ls").about("List leases held by running commands"))
        .subcommand(
            Command::new("revoke")
                .about("Stop the command holding a lease; it revokes the token on exit")
                .arg(Arg::new("id").required(true)),
        )
}

fn login_command() -> Command {
    Command::new("login")
        .about("Sign the browser an agent drives in to a site; the agent never sees the password")
        .arg(
            Arg::new("site")
                .value_name("SITE")
                .help("Host of the tab to sign in, when several are open"),
        )
        .arg(
            Arg::new("cdp")
                .long("cdp")
                .default_value("http://127.0.0.1:9222")
                .help("Chrome DevTools address of the browser"),
        )
        .arg(Arg::new("item").long("item").value_name("ITEM"))
}

fn scan_command() -> Command {
    Command::new("scan")
        .about("Find plaintext secrets in files, staged changes or your home folder without printing them")
        .arg(Arg::new("paths").num_args(0..).value_name("PATH"))
        .arg(
            Arg::new("staged")
                .long("staged")
                .help("Check what the next commit would add")
                .action(ArgAction::SetTrue)
                .conflicts_with_all(["paths", "home", "install-hook"]),
        )
        .arg(
            Arg::new("home")
                .long("home")
                .help("Find .env files and SSH keys without a passphrase under your home folder")
                .action(ArgAction::SetTrue)
                .conflicts_with_all(["paths", "install-hook"]),
        )
        .arg(
            Arg::new("install-hook")
                .long("install-hook")
                .help("Check every commit in this repository with a Git pre-commit hook")
                .action(ArgAction::SetTrue)
                .conflicts_with("paths"),
        )
}

fn health_commands() -> [Command; 2] {
    [
        Command::new("status").about("Show whether vaultd is locked"),
        Command::new("doctor").about("Check vaultd, the app, the shell hook, this project and plugins"),
    ]
}

fn grant_command() -> Command {
    Command::new("grant")
        .about("Let an agent use some secrets without asking each time")
        .subcommand_required(true)
        .subcommand(
            Command::new("add")
                .about("Let an agent use secrets in this project without asking each time")
                .arg(Arg::new("project").long("project").default_value("."))
                .arg(Arg::new("agent").long("agent").required(true))
                .arg(Arg::new("secrets").long("secrets").required(true))
                .arg(Arg::new("mode").long("mode").default_value("exec"))
                .arg(Arg::new("command").long("command").action(ArgAction::Append))
                .arg(Arg::new("for").long("for").default_value("30d")),
        )
        .subcommand(Command::new("ls").about("List active grants"))
        .subcommand(
            Command::new("revoke")
                .about("Take a grant back now")
                .arg(Arg::new("id").required(true)),
        )
}

#[cfg(test)]
mod tests {
    use super::command;

    #[test]
    fn generates_a_command_per_op() {
        command().debug_assert();
        let matches = command().try_get_matches_from(["vault", "item", "get", "--id", "abc"]);
        let op = matches.as_ref().ok().and_then(super::op_id).map(|(id, _)| id);
        assert_eq!(op.as_deref(), Some("item.get"));
    }

    #[test]
    fn secret_fields_are_not_flags() {
        let matches = command().try_get_matches_from([
            "vault",
            "item",
            "create",
            "--type",
            "login",
            "--title",
            "x",
            "--fields",
            "password=hunter2",
        ]);
        assert!(matches.is_err());
    }
}
