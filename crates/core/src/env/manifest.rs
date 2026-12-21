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
    Missing,
}

impl Entry {
    pub fn source(&self) -> Source<'_> {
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
    #[error("`{0}` sets more than one of ref, sealed and value")]
    Ambiguous(String),
    #[error("`{name}` has a bad reference: {reason}")]
    Reference { name: String, reason: String },
    #[error("`{name}` is not a valid {kind}")]
    Type { name: String, kind: &'static str },
    #[error("`{0}` sets from without sealed")]
    FromWithoutSealed(String),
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
            ];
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
    use super::{Kind, Manifest, ManifestError, Source};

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
