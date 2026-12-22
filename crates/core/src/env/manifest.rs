use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::model::DEFAULT_VAULT;
use crate::proxy::rules::{Proxy, ProxyError};
use crate::registry::{Address, AgentPolicy};

pub const FILE: &str = "vault.toml";
pub const LOCAL_FILE: &str = "vault.local.toml";

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    #[serde(default)]
    pub project: Project,
    #[serde(default)]
    pub recipients: BTreeMap<String, String>,
    #[serde(default)]
    pub env: BTreeMap<String, Entry>,
    #[serde(default)]
    pub profiles: BTreeMap<String, Profile>,
    #[serde(default)]
    pub shell: Shell,
    // grant 제안은 사람이 승인하기 전까지 아무 힘이 없다. 형식은 grant 구현에서 정한다.
    #[serde(default)]
    pub grants: Vec<toml::Table>,
    #[serde(default)]
    pub proxy: Proxy,
    // Lua 플러그인 출처. "owner/repo#tag" 또는 { path = "..." }.
    #[serde(default)]
    pub plugins: BTreeMap<String, PluginSource>,
    // 이름 붙인 provider와 lease 설정. `plugin`(Lua) 또는 내장 `kind` 하나와 그 설정 값.
    #[serde(default)]
    pub providers: BTreeMap<String, toml::Table>,
    #[serde(default)]
    pub leases: BTreeMap<String, toml::Table>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum PluginSource {
    Git(String),
    Path { path: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitPlugin<'a> {
    pub owner: &'a str,
    pub repo: &'a str,
    pub tag: &'a str,
}

impl PluginSource {
    // 고정 버전만 받는다. 태그 없는 브랜치 참조는 같은 vault.toml이 다른 코드를 돌리게 만든다.
    pub fn git(&self) -> Option<GitPlugin<'_>> {
        let Self::Git(spec) = self else {
            return None;
        };
        let (path, tag) = spec.split_once('#')?;
        let (owner, repo) = path.split_once('/')?;
        let word = |s: &str| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        };
        (word(owner) && word(repo) && word(tag) && !repo.contains("..")).then_some(GitPlugin {
            owner,
            repo,
            tag,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_vault")]
    pub vault: String,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            name: String::new(),
            vault: default_vault(),
        }
    }
}

fn default_vault() -> String {
    DEFAULT_VAULT.to_owned()
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    #[serde(default)]
    pub env: BTreeMap<String, Entry>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shell {
    #[serde(default)]
    pub load: ShellLoad,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShellLoad {
    #[default]
    Policy,
    Plain,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    #[serde(rename = "ref")]
    pub reference: Option<String>,
    pub sealed: Option<String>,
    // sealed 값의 원본 항목. `vault env reseal`이 이 항목에서 값을 다시 읽어 암호화한다.
    pub from: Option<String>,
    pub value: Option<Scalar>,
    // provider에서 읽는 값. key가 없으면 환경 변수 이름을 키로 쓴다.
    pub provider: Option<String>,
    pub key: Option<String>,
    // 실행할 때마다 새로 발급하고 끝나면 회수하는 단기 토큰.
    pub lease: Option<String>,
    #[serde(default = "exec")]
    pub agent: AgentPolicy,
    #[serde(rename = "type")]
    pub kind: Option<Kind>,
    pub description: Option<String>,
    #[serde(default = "yes")]
    pub required: bool,
    #[serde(default = "yes")]
    pub shell: bool,
}

fn exec() -> AgentPolicy {
    AgentPolicy::Exec
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Scalar {
    Text(String),
    Integer(i64),
    Float(f64),
    Boolean(bool),
}

impl Scalar {
    pub fn text(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Integer(n) => n.to_string(),
            Self::Float(n) => n.to_string(),
            Self::Boolean(b) => b.to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Text,
    Secret,
    Number,
    Boolean,
    Url,
    Json,
    File,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source<'a> {
    Reference(&'a str),
    Sealed(&'a str),
    Value(String),
    Provider { provider: &'a str, key: Option<&'a str> },
    Lease(&'a str),
    Missing,
}

impl Entry {
    pub fn source(&self) -> Source<'_> {
        if let Some(provider) = &self.provider {
            return Source::Provider {
                provider,
                key: self.key.as_deref(),
            };
        }
        if let Some(lease) = &self.lease {
            return Source::Lease(lease);
        }
        match (&self.reference, &self.sealed, &self.value) {
            (Some(reference), _, _) => Source::Reference(reference),
            (_, Some(sealed), _) => Source::Sealed(sealed),
            (_, _, Some(value)) => Source::Value(value.text()),
            _ => Source::Missing,
        }
    }

    pub fn kind(&self) -> Kind {
        self.kind.unwrap_or(if self.value.is_some() {
            Kind::Text
        } else {
            Kind::Secret
        })
    }

    pub fn is_secret(&self) -> bool {
        self.value.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ManifestError {
    #[error("{0}")]
    Syntax(String),
    #[error("`{0}` sets more than one of ref, sealed, value, provider and lease")]
    Ambiguous(String),
    #[error("`{name}` has a bad reference: {reason}")]
    Reference { name: String, reason: String },
    #[error("`{name}` is not a valid {kind}")]
    Type { name: String, kind: &'static str },
    #[error("`{0}` sets from without sealed")]
    FromWithoutSealed(String),
    #[error("`{name}` uses {what} `{target}`, which is not declared")]
    Undeclared {
        name: String,
        what: &'static str,
        target: String,
    },
    #[error("`{0}` sets key without provider")]
    KeyWithoutProvider(String),
    #[error("{what} `{name}` needs exactly one of plugin and kind")]
    PluginOrKind { what: &'static str, name: String },
    #[error("plugin `{0}` must be owner/repo#tag or {{ path = \"...\" }}")]
    PluginSource(String),
    #[error("no profile `{0}`")]
    UnknownProfile(String),
    #[error(transparent)]
    Proxy(#[from] ProxyError),
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self, ManifestError> {
        let manifest: Self =
            toml::from_str(text).map_err(|e| ManifestError::Syntax(e.message().to_owned()))?;
        manifest.check()?;
        Ok(manifest)
    }

    // vault.local.toml은 커밋하지 않는 개인 덮어쓰기다. 같은 키는 항목째 바꾼다.
    #[must_use]
    pub fn overlay(mut self, local: Self) -> Self {
        self.env.extend(local.env);
        for (name, profile) in local.profiles {
            self.profiles.entry(name).or_default().env.extend(profile.env);
        }
        self.recipients.extend(local.recipients);
        self.proxy.rules.extend(local.proxy.rules);
        self.proxy.pass.extend(local.proxy.pass);
        self.plugins.extend(local.plugins);
        self.providers.extend(local.providers);
        self.leases.extend(local.leases);
        self
    }

    pub fn env_for(&self, profile: Option<&str>) -> Result<BTreeMap<&str, &Entry>, ManifestError> {
        let mut env: BTreeMap<&str, &Entry> = self.env.iter().map(|(k, v)| (k.as_str(), v)).collect();
        if let Some(name) = profile {
            let profile = self
                .profiles
                .get(name)
                .ok_or_else(|| ManifestError::UnknownProfile(name.to_owned()))?;
            env.extend(profile.env.iter().map(|(k, v)| (k.as_str(), v)));
        }
        Ok(env)
    }

    pub fn missing(&self, profile: Option<&str>) -> Result<Vec<&str>, ManifestError> {
        Ok(self
            .env_for(profile)?
            .into_iter()
            .filter(|(_, entry)| entry.required && entry.source() == Source::Missing)
            .map(|(name, _)| name)
            .collect())
    }

    fn check(&self) -> Result<(), ManifestError> {
        let entries = self
            .env
            .iter()
            .chain(self.profiles.values().flat_map(|p| p.env.iter()));
        for (name, entry) in entries {
            let sources = [
                entry.reference.is_some(),
                entry.sealed.is_some(),
                entry.value.is_some(),
                entry.provider.is_some(),
                entry.lease.is_some(),
            ];
            if entry.key.is_some() && entry.provider.is_none() {
                return Err(ManifestError::KeyWithoutProvider(name.clone()));
            }
            for (what, target, declared) in [
                ("provider", &entry.provider, &self.providers),
                ("lease", &entry.lease, &self.leases),
            ] {
                if let Some(target) = target
                    && !declared.contains_key(target)
                {
                    return Err(ManifestError::Undeclared {
                        name: name.clone(),
                        what,
                        target: target.clone(),
                    });
                }
            }
            if sources.iter().filter(|set| **set).count() > 1 {
                return Err(ManifestError::Ambiguous(name.clone()));
            }
            if entry.from.is_some() && entry.sealed.is_none() {
                return Err(ManifestError::FromWithoutSealed(name.clone()));
            }
            if let Some(reference) = entry.reference.as_ref().or(entry.from.as_ref()) {
                Address::parse(reference).map_err(|e| ManifestError::Reference {
                    name: name.clone(),
                    reason: e.to_string(),
                })?;
            }
            if let Some(value) = &entry.value {
                check_type(name, entry.kind(), &value.text())?;
            }
        }
        for (what, table) in [("provider", &self.providers), ("lease", &self.leases)] {
            for (name, config) in table {
                let plugin = config.get("plugin").and_then(toml::Value::as_str);
                if plugin.is_some() == config.contains_key("kind") {
                    return Err(ManifestError::PluginOrKind {
                        what,
                        name: name.clone(),
                    });
                }
                if let Some(plugin) = plugin
                    && !self.plugins.contains_key(plugin)
                {
                    return Err(ManifestError::Undeclared {
                        name: name.clone(),
                        what: "plugin",
                        target: plugin.to_owned(),
                    });
                }
            }
        }
        for (name, source) in &self.plugins {
            if matches!(source, PluginSource::Git(_)) && source.git().is_none() {
                return Err(ManifestError::PluginSource(name.clone()));
            }
        }
        self.proxy.check(|secret| {
            self.env.contains_key(secret) || self.profiles.values().any(|p| p.env.contains_key(secret))
        })?;
        Ok(())
    }
}

pub fn check_type(name: &str, kind: Kind, value: &str) -> Result<(), ManifestError> {
    let ok = match kind {
        Kind::Text | Kind::Secret | Kind::File => true,
        Kind::Number => value.trim().parse::<f64>().is_ok_and(f64::is_finite),
        Kind::Boolean => matches!(value.trim(), "true" | "false" | "1" | "0"),
        Kind::Url => value.split_once("://").is_some_and(|(scheme, rest)| {
            !scheme.is_empty() && !rest.is_empty() && !value.contains(char::is_whitespace)
        }),
        Kind::Json => serde_json::from_str::<serde_json::Value>(value).is_ok(),
    };
    if ok {
        Ok(())
    } else {
        Err(ManifestError::Type {
            name: name.to_owned(),
            kind: kind_name(kind),
        })
    }
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Text => "text",
        Kind::Secret => "secret",
        Kind::Number => "number",
        Kind::Boolean => "boolean",
        Kind::Url => "URL",
        Kind::Json => "JSON",
        Kind::File => "file",
    }
}

#[cfg(test)]
mod tests {
    use super::{GitPlugin, Kind, Manifest, ManifestError, Source};

    const SAMPLE: &str = r#"
[project]
name = "folio"
vault = "dev"

[recipients]
rhseung = "age1example"

[env]
DATABASE_URL = { ref = "vault://dev/supabase/connection_string", description = "Postgres" }
STRIPE_SECRET_KEY = { ref = "vault://dev/stripe/secret_key", agent = "proxy" }
SENTRY_DSN = { sealed = "-----BEGIN AGE ENCRYPTED FILE-----" }
NEXT_PUBLIC_SUPABASE_URL = { value = "https://xyz.supabase.co", type = "url" }
PORT = { value = 3000, type = "number" }
OPENAI_API_KEY = { required = true }
OPTIONAL_TOKEN = { required = false }

[profiles.production.env]
DATABASE_URL = { ref = "vault://dev/supabase-prod/connection_string" }

[shell]
load = "plain"
"#;

    #[test]
    fn parses_the_documented_shape() -> Result<(), ManifestError> {
        let manifest = Manifest::parse(SAMPLE)?;
        assert_eq!(manifest.project.vault, "dev");
        assert_eq!(
            manifest.env["STRIPE_SECRET_KEY"].agent,
            crate::registry::AgentPolicy::Proxy
        );
        assert_eq!(manifest.env["PORT"].source(), Source::Value("3000".into()));
        assert_eq!(manifest.env["SENTRY_DSN"].kind(), Kind::Secret);
        assert!(!manifest.env["NEXT_PUBLIC_SUPABASE_URL"].is_secret());
        let prod = manifest.env_for(Some("production"))?;
        assert_eq!(
            prod["DATABASE_URL"].source(),
            Source::Reference("vault://dev/supabase-prod/connection_string")
        );
        assert_eq!(manifest.missing(None)?, vec!["OPENAI_API_KEY"]);
        assert!(matches!(
            manifest.env_for(Some("staging")),
            Err(ManifestError::UnknownProfile(_))
        ));
        Ok(())
    }

    #[test]
    fn reads_providers_leases_and_plugins() -> Result<(), ManifestError> {
        let manifest = Manifest::parse(
            r#"[plugins]
doppler = "acme/vault-doppler#v1.2.0"
local = { path = "plugins/team.lua" }

[providers.doppler]
plugin = "doppler"
project = "web"

[leases.gh]
kind = "github-app"
app_id = 1
installation_id = 2
private_key = "vault://dev/gh-app/private key"

[env]
DATABASE_URL = { provider = "doppler", key = "DB_URL" }
SENTRY_DSN = { provider = "doppler" }
GITHUB_TOKEN = { lease = "gh" }
"#,
        )?;
        assert_eq!(
            manifest.env["DATABASE_URL"].source(),
            Source::Provider {
                provider: "doppler",
                key: Some("DB_URL")
            }
        );
        assert_eq!(
            manifest.env["SENTRY_DSN"].source(),
            Source::Provider {
                provider: "doppler",
                key: None
            }
        );
        assert_eq!(manifest.env["GITHUB_TOKEN"].source(), Source::Lease("gh"));
        let git = manifest.plugins["doppler"].git();
        assert_eq!(
            git,
            Some(GitPlugin {
                owner: "acme",
                repo: "vault-doppler",
                tag: "v1.2.0"
            })
        );
        assert_eq!(manifest.plugins["local"].git(), None);
        Ok(())
    }

    #[test]
    fn rejects_bad_providers_and_leases() {
        let bad = [
            // 선언하지 않은 provider
            r#"[env]
A = { provider = "nope" }"#,
            // key는 provider와만
            r#"[env]
A = { ref = "vault://x/y/z", key = "K" }"#,
            // 두 출처
            r#"[leases.gh]
kind = "command"
mint = ["x"]
[env]
A = { lease = "gh", value = "x" }"#,
            // plugin과 kind를 둘 다
            r#"[plugins]
p = { path = "p.lua" }
[providers.x]
plugin = "p"
kind = "command""#,
            // 선언하지 않은 플러그인
            r#"[providers.x]
plugin = "missing""#,
            // 태그 없는 git 플러그인
            r#"[plugins]
p = "acme/repo""#,
            r#"[plugins]
p = "acme/../repo#v1""#,
        ];
        for text in bad {
            assert!(Manifest::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn rejects_bad_entries() {
        let bad = [
            r#"[env]
A = { ref = "vault://x/y", value = "z" }"#,
            r#"[env]
A = { ref = "https://x" }"#,
            r#"[env]
A = { value = "abc", type = "number" }"#,
            r#"[env]
A = { value = "x", colour = "red" }"#,
            r"[projects]",
        ];
        for text in bad {
            assert!(Manifest::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn local_file_overrides_entries() -> Result<(), ManifestError> {
        let manifest = Manifest::parse(SAMPLE)?.overlay(Manifest::parse(
            r#"[env]
OPENAI_API_KEY = { ref = "vault://personal/openai" }"#,
        )?);
        assert_eq!(manifest.missing(None)?.len(), 0);
        Ok(())
    }

    #[test]
    fn proxy_rules_name_secrets_in_env() -> Result<(), Box<dyn std::error::Error>> {
        let good = r#"[env]
STRIPE = { ref = "vault://dev/stripe/key", agent = "proxy" }

[proxy]
pass = ["api.anthropic.com"]

[proxy.rules.stripe]
secret = "STRIPE"
host = "api.stripe.com"
"#;
        let manifest = Manifest::parse(good)?;
        assert_eq!(manifest.proxy.rules["stripe"].format, "Bearer {}");
        assert_eq!(manifest.proxy.pass, ["api.anthropic.com"]);
        let bad = good.replace("secret = \"STRIPE\"", "secret = \"OTHER\"");
        assert!(matches!(Manifest::parse(&bad), Err(ManifestError::Proxy(_))));
        Ok(())
    }
}
