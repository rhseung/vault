mod builtin;
mod github_app;
mod lua;
pub mod store;

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};
use vault_core::env::manifest::{Manifest, PluginSource};
use vault_core::model::Secret;
use vault_core::refs::template;
use zeroize::Zeroizing;

pub use lua::LuaPlugin;

#[derive(Debug)]
pub enum RuntimeError {
    Lua(String, String),
    Missing(String, String),
    Plugin(String),
    Io(std::io::Error),
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lua(plugin, message) => write!(f, "plugin `{plugin}`: {message}"),
            Self::Missing(plugin, function) => write!(f, "plugin `{plugin}` has no `{function}`"),
            Self::Plugin(message) => f.write_str(message),
            Self::Io(error) => error.fmt(f),
        }
    }
}

impl From<std::io::Error> for RuntimeError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

fn plugin_error(message: impl Into<String>) -> RuntimeError {
    RuntimeError::Plugin(message.into())
}

// 값은 어디서 가져오나. 내장 vault·age·plain은 vault.toml의 ref·sealed·value가 맡고, 나머지는 이 trait를 따른다.
pub trait Provider {
    fn get(&self, key: &str) -> Result<Secret, RuntimeError>;
    fn get_batch(&self, keys: &[&str]) -> Result<BTreeMap<String, Secret>, RuntimeError> {
        keys.iter()
            .map(|key| self.get(key).map(|value| ((*key).to_owned(), value)))
            .collect()
    }
    fn put(&self, key: &str, value: &Secret) -> Result<(), RuntimeError>;
    // vault.toml에 그대로 적을 수 있는 암호문을 돌려준다. 못 하는 provider는 None.
    fn encrypt(&self, value: &Secret) -> Result<Option<String>, RuntimeError>;
    fn test(&self) -> Result<(), RuntimeError>;
}

// 실행마다 새로 발급하고 끝나면 회수하는 단기 토큰.
pub trait Lease {
    fn mint(&self) -> Result<Minted, RuntimeError>;
    // 같은 값의 만료를 늦춘다. 새 만료 시각(ms), 늘릴 수 없으면 None.
    fn renew(&self, minted: &Minted) -> Result<Option<u64>, RuntimeError>;
    fn revoke(&self, minted: &Minted) -> Result<(), RuntimeError>;
}

pub struct Minted {
    pub value: Secret,
    pub id: Option<String>,
    pub expires_ms: Option<u64>,
    // 회수할 때 플러그인이 다시 받는 값. 값 자체가 들어 있을 수 있어 밖으로 내보내지 않는다.
    pub handle: Zeroizing<String>,
}

impl fmt::Debug for Minted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Minted")
            .field("id", &self.id)
            .field("expires_ms", &self.expires_ms)
            .finish_non_exhaustive()
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

pub(crate) fn exec(command: &[String], stdin: Option<&str>) -> std::io::Result<Output> {
    let Some((program, rest)) = command.split_first() else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "empty command",
        ));
    };
    let mut child = Command::new(program)
        .args(rest)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        pipe.write_all(text.as_bytes())?;
    }
    child.wait_with_output()
}

pub(crate) fn http(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<String>,
) -> Result<(u16, Zeroizing<String>), RuntimeError> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut builder = ureq::http::Request::builder().method(method).uri(url);
    for (k, v) in headers {
        builder = builder.header(*k, *v);
    }
    let request = builder
        .body(body.unwrap_or_default())
        .map_err(|e| plugin_error(e.to_string()))?;
    let mut response = agent
        .run(request)
        .map_err(|e| plugin_error(format!("{url}: {e}")))?;
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_to_string()
        .map_err(|e| plugin_error(e.to_string()))?;
    Ok((status, Zeroizing::new(text)))
}

// vault.toml의 provider·lease 설정. 값이 vault:// 참조인 칸은 실행 전에 데몬이 채운다.
pub struct Config<'a> {
    pub what: &'static str,
    pub name: &'a str,
    pub table: &'a toml::Table,
}

impl Config<'_> {
    pub fn slot(&self, key: &str) -> String {
        format!("__vault.{}.{}.{key}", self.what, self.name)
    }

    pub fn references(&self) -> Vec<(String, String)> {
        self.table
            .iter()
            .filter_map(|(key, value)| {
                value
                    .as_str()
                    .filter(|v| template::is_reference(v))
                    .map(|reference| (self.slot(key), reference.to_owned()))
            })
            .collect()
    }

    fn json(&self, filled: &BTreeMap<String, Secret>) -> Result<Value, RuntimeError> {
        let mut out = Map::new();
        for (key, value) in self.table {
            if matches!(key.as_str(), "plugin" | "kind") {
                continue;
            }
            let value = match value.as_str().filter(|v| template::is_reference(v)) {
                Some(_) => match filled.get(&self.slot(key)) {
                    Some(secret) => Value::String(secret.expose().to_owned()),
                    None => {
                        return Err(plugin_error(format!(
                            "{} `{}` reads `{key}` from Vault and vaultd is not running",
                            self.what, self.name
                        )));
                    }
                },
                None => serde_json::to_value(value).map_err(|e| plugin_error(e.to_string()))?,
            };
            out.insert(key.clone(), value);
        }
        Ok(Value::Object(out))
    }
}

pub fn configs<'a>(manifest: &'a Manifest, providers: &[&str], leases: &[&str]) -> Vec<Config<'a>> {
    let mut out = Vec::new();
    for (what, names, table) in [
        ("provider", providers, &manifest.providers),
        ("lease", leases, &manifest.leases),
    ] {
        for (name, config) in table {
            if names.contains(&name.as_str()) {
                out.push(Config {
                    what,
                    name,
                    table: config,
                });
            }
        }
    }
    out
}

fn cache_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .map(|dir| dir.join("vault/plugins"))
}

pub fn plugin_file(root: &Path, source: &PluginSource) -> Option<PathBuf> {
    match source {
        PluginSource::Path { path } => {
            let path = root.join(path);
            Some(if path.is_dir() {
                path.join("plugin.lua")
            } else {
                path
            })
        }
        PluginSource::Git(_) => {
            let git = source.git()?;
            Some(
                cache_dir()?
                    .join(git.owner)
                    .join(git.repo)
                    .join(git.tag)
                    .join("plugin.lua"),
            )
        }
    }
}

// git 플러그인은 `vault plugin fetch`로 받아 둔 것만 쓴다. 실행 중에 몰래 새 코드를 내려받지 않는다.
pub fn plugin_source(root: &Path, manifest: &Manifest, name: &str) -> Result<String, RuntimeError> {
    let source = manifest
        .plugins
        .get(name)
        .ok_or_else(|| plugin_error(format!("no plugin `{name}` in [plugins]")))?;
    let file =
        plugin_file(root, source).ok_or_else(|| plugin_error(format!("plugin `{name}` has no source")))?;
    fs::read_to_string(&file).map_err(|_| match source {
        PluginSource::Git(_) => plugin_error(format!(
            "plugin `{name}` is not downloaded; run `vault plugin fetch`"
        )),
        PluginSource::Path { .. } => plugin_error(format!("plugin `{name}`: cannot read {}", file.display())),
    })
}

pub fn fetch(root: &Path, manifest: &Manifest) -> Result<Vec<(String, String)>, RuntimeError> {
    let mut out = Vec::new();
    for (name, source) in &manifest.plugins {
        let Some(git) = source.git() else {
            continue;
        };
        let url = format!(
            "https://raw.githubusercontent.com/{}/{}/{}/plugin.lua",
            git.owner, git.repo, git.tag
        );
        let (status, body) = http("GET", &url, &[("User-Agent", "vault-cli")], None)?;
        if status != 200 {
            return Err(plugin_error(format!("{url}: HTTP {status}")));
        }
        LuaPlugin::load(name, &body)?;
        let file = plugin_file(root, source).ok_or_else(|| plugin_error("set HOME"))?;
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(&file, body.as_bytes())?;
        out.push((
            name.clone(),
            hex(ring::digest::digest(&ring::digest::SHA256, body.as_bytes()).as_ref()),
        ));
    }
    Ok(out)
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    use fmt::Write as _;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

pub fn provider(
    root: &Path,
    manifest: &Manifest,
    name: &str,
    filled: &BTreeMap<String, Secret>,
) -> Result<Box<dyn Provider>, RuntimeError> {
    let table = manifest
        .providers
        .get(name)
        .ok_or_else(|| plugin_error(format!("no provider `{name}`")))?;
    let config = Config {
        what: "provider",
        name,
        table,
    }
    .json(filled)?;
    if let Some(plugin) = table.get("plugin").and_then(toml::Value::as_str) {
        let source = plugin_source(root, manifest, plugin)?;
        return Ok(Box::new(builtin::LuaProvider::new(plugin, &source, config)?));
    }
    match table.get("kind").and_then(toml::Value::as_str) {
        Some("command") => Ok(Box::new(builtin::CommandProvider::new(name, &config)?)),
        Some(kind) => Err(plugin_error(format!("provider `{name}`: unknown kind `{kind}`"))),
        None => Err(plugin_error(format!("provider `{name}` needs plugin or kind"))),
    }
}

pub fn lease(
    root: &Path,
    manifest: &Manifest,
    name: &str,
    filled: &BTreeMap<String, Secret>,
) -> Result<Box<dyn Lease + Send>, RuntimeError> {
    let table = manifest
        .leases
        .get(name)
        .ok_or_else(|| plugin_error(format!("no lease `{name}`")))?;
    let config = Config {
        what: "lease",
        name,
        table,
    }
    .json(filled)?;
    if let Some(plugin) = table.get("plugin").and_then(toml::Value::as_str) {
        let source = plugin_source(root, manifest, plugin)?;
        return Ok(Box::new(builtin::LuaLease::new(plugin, source, config)?));
    }
    match table.get("kind").and_then(toml::Value::as_str) {
        Some("command") => Ok(Box::new(builtin::CommandLease::new(name, &config)?)),
        Some("github-app") => Ok(Box::new(github_app::GithubApp::new(name, &config)?)),
        Some(kind) => Err(plugin_error(format!("lease `{name}`: unknown kind `{kind}`"))),
        None => Err(plugin_error(format!("lease `{name}` needs plugin or kind"))),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use serde_json::json;
    use vault_core::env::manifest::Manifest;
    use vault_core::model::Secret;

    use super::store::{Session, Want};
    use super::{LuaPlugin, RuntimeError};

    const PLUGIN: &str = r#"
local M = {}
function M.get(config, key)
  return config.prefix .. key
end
function M.get_batch(config, keys)
  local out = {}
  for _, key in ipairs(keys) do out[key] = config.prefix .. key end
  return out
end
function M.mint(config)
  return { value = vault.base64.encode("lease:" .. config.scope), id = "lease-1", expires_in = 60 }
end
function M.revoke(config, lease)
  vault.log("revoked " .. lease.id)
end
function M.shape()
  return vault.json.decode(vault.json.encode({ a = 1, b = { "x" } }))
end
function M.escape()
  return tostring(io) .. tostring(os) .. tostring(require) .. tostring(dofile) .. tostring(load)
end
return M
"#;

    fn scratch(name: &str) -> Result<PathBuf, RuntimeError> {
        let dir = std::env::temp_dir().join(format!("vault-runtime-{name}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("plugins"))?;
        std::fs::write(dir.join("plugins/team.lua"), PLUGIN)?;
        Ok(dir)
    }

    #[test]
    fn plugins_get_helpers_but_no_files_or_processes_of_their_own() -> Result<(), RuntimeError> {
        let plugin = LuaPlugin::load("team", PLUGIN)?;
        assert_eq!(plugin.call("shape", &[])?, json!({ "a": 1, "b": ["x"] }));
        assert_eq!(plugin.call("escape", &[])?, json!("nilnilnilnilnil"));
        assert!(plugin.has("mint"));
        assert!(!plugin.has("renew"));
        assert!(matches!(
            plugin.call("renew", &[]),
            Err(RuntimeError::Missing(..))
        ));
        Ok(())
    }

    #[test]
    fn a_runaway_plugin_hits_the_memory_limit() {
        let plugin = LuaPlugin::load(
            "greedy",
            "return { grow = function() local t = {} for i = 1, 1e9 do t[i] = string.rep('x', 1024) end end }",
        );
        assert!(matches!(
            plugin.and_then(|p| p.call("grow", &[])),
            Err(RuntimeError::Lua(..))
        ));
    }

    #[test]
    fn providers_and_leases_fill_the_environment() -> Result<(), RuntimeError> {
        let root = scratch("session")?;
        let manifest = Manifest::parse(
            r#"[plugins]
team = { path = "plugins/team.lua" }

[providers.team]
plugin = "team"
prefix = "v-"

[leases.short]
plugin = "team"
scope = "read"

[leases.echo]
kind = "command"
mint = ["sh", "-c", "printf 'cmd-token\n'"]
revoke = ["sh", "-c", "cat > /dev/null"]
ttl = 900

[env]
A = { provider = "team", key = "alpha" }
B = { provider = "team" }
C = { lease = "short" }
D = { lease = "short" }
E = { lease = "echo" }
"#,
        )
        .map_err(|e| RuntimeError::Plugin(e.to_string()))?;
        let wants: Vec<Want> = manifest
            .env
            .iter()
            .map(|(name, entry)| match entry.source() {
                vault_core::env::manifest::Source::Provider { provider, key } => Want {
                    env: name.clone(),
                    provider: Some((provider.to_owned(), key.unwrap_or(name).to_owned())),
                    lease: None,
                },
                vault_core::env::manifest::Source::Lease(lease) => Want {
                    env: name.clone(),
                    provider: None,
                    lease: Some(lease.to_owned()),
                },
                _ => unreachable!(),
            })
            .collect();
        let (values, session) = Session::open(&root, &manifest, &wants, &BTreeMap::new(), "test")?;
        let got: BTreeMap<&str, &str> = values.iter().map(|(k, v)| (k.as_str(), v.expose())).collect();
        assert_eq!(got["A"], "v-alpha");
        assert_eq!(got["B"], "v-B");
        assert_eq!(got["C"], "bGVhc2U6cmVhZA==");
        assert_eq!(got["C"], got["D"]);
        assert_eq!(got["E"], "cmd-token");
        assert!(!session.is_empty());
        session.close();
        let _ = std::fs::remove_dir_all(root);
        Ok(())
    }

    #[test]
    fn config_references_need_vaultd() -> Result<(), RuntimeError> {
        let root = scratch("refs")?;
        let manifest = Manifest::parse(
            r#"[plugins]
team = { path = "plugins/team.lua" }

[providers.team]
plugin = "team"
prefix = "vault://dev/team/prefix"

[env]
A = { provider = "team" }
"#,
        )
        .map_err(|e| RuntimeError::Plugin(e.to_string()))?;
        let wants = [Want {
            env: "A".into(),
            provider: Some(("team".into(), "A".into())),
            lease: None,
        }];
        let configs = super::configs(&manifest, &["team"], &[]);
        assert_eq!(
            configs[0].references(),
            vec![(
                "__vault.provider.team.prefix".to_owned(),
                "vault://dev/team/prefix".to_owned()
            )]
        );
        assert!(Session::open(&root, &manifest, &wants, &BTreeMap::new(), "").is_err());
        let filled = BTreeMap::from([("__vault.provider.team.prefix".to_owned(), Secret::new("p-"))]);
        let (values, session) = Session::open(&root, &manifest, &wants, &filled, "")?;
        assert_eq!(values["A"].expose(), "p-A");
        session.close();
        let _ = std::fs::remove_dir_all(root);
        Ok(())
    }

    #[test]
    fn github_app_rejects_a_key_that_is_not_rsa() {
        let config = json!({ "app_id": 1, "installation_id": 2, "private_key": "-----BEGIN RSA PRIVATE KEY-----\nAAAA\n-----END RSA PRIVATE KEY-----" });
        assert!(super::github_app::GithubApp::new("gh", &config).is_err());
        let config = json!({ "app_id": "x", "installation_id": 2, "private_key": "" });
        assert!(super::github_app::GithubApp::new("gh", &config).is_err());
    }
}
