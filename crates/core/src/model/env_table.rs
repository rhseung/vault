use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::Secret;
use crate::env::dotenv;

pub const DEFAULT_PROFILE: &str = "default";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ValueKind {
    #[default]
    Secret,
    Text,
    Number,
    Boolean,
    Url,
    Json,
    File,
}

impl ValueKind {
    // 이름이 비밀을 말하면 값이 무엇이든 숨긴다. 그 밖에는 값 모양으로 고르고, 모르면 숨김 쪽으로 둔다.
    pub fn guess(key: &str, value: &str) -> Self {
        const SECRET: &[&str] = &[
            "KEY",
            "SECRET",
            "TOKEN",
            "PASSWORD",
            "PASS",
            "PWD",
            "CREDENTIAL",
            "PRIVATE",
            "AUTH",
            "DSN",
        ];
        let upper = key.to_ascii_uppercase();
        if upper.split('_').any(|part| SECRET.contains(&part)) {
            return Self::Secret;
        }
        let value = value.trim();
        if matches!(value, "true" | "false" | "TRUE" | "FALSE") {
            Self::Boolean
        } else if value.parse::<f64>().is_ok() {
            Self::Number
        } else if is_url(value) && !has_credentials(value) {
            Self::Url
        } else if (value.starts_with('{') || value.starts_with('['))
            && serde_json::from_str::<serde_json::Value>(value).is_ok()
        {
            Self::Json
        } else if dotenv::is_public(key) {
            Self::Text
        } else {
            Self::Secret
        }
    }

    pub fn concealed(self) -> bool {
        self == Self::Secret
    }
}

fn is_url(value: &str) -> bool {
    value.split_once("://").is_some_and(|(scheme, rest)| {
        !scheme.is_empty()
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
            && !rest.is_empty()
    })
}

fn has_credentials(value: &str) -> bool {
    value
        .split_once("://")
        .and_then(|(_, rest)| rest.split('/').next())
        .is_some_and(|authority| authority.contains('@'))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvRow {
    pub key: String,
    #[serde(default, rename = "type")]
    pub kind: ValueKind,
    #[serde(default)]
    pub values: BTreeMap<String, Secret>,
}

impl EnvRow {
    // 프로필에 값이 없으면 default 값을 쓴다. 프로필마다 같은 값을 되풀이해 적지 않게 하려는 것이다.
    pub fn value(&self, profile: &str) -> Option<&Secret> {
        self.values
            .get(profile)
            .or_else(|| self.values.get(DEFAULT_PROFILE))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvTable {
    #[serde(default)]
    pub rows: Vec<EnvRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Difference {
    OnlyLeft,
    OnlyRight,
    Different,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Pasted {
    pub added: Vec<String>,
    pub changed: Vec<String>,
}

impl EnvTable {
    pub fn parse(raw: &str) -> Option<Self> {
        if raw.trim().is_empty() {
            return Some(Self::default());
        }
        serde_json::from_str(raw).ok()
    }

    pub fn to_value(&self) -> Secret {
        Secret::new(serde_json::to_string(self).unwrap_or_default())
    }

    pub fn row(&self, key: &str) -> Option<&EnvRow> {
        self.rows.iter().find(|r| r.key == key)
    }

    pub fn profiles(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for profile in self.rows.iter().flat_map(|r| r.values.keys()) {
            if !out.contains(profile) {
                out.push(profile.clone());
            }
        }
        out.sort_by_key(|p| (p != DEFAULT_PROFILE, p.clone()));
        out
    }

    // .env 붙여넣기. 이미 있는 키는 그 프로필 값만 바꾸고 종류는 건드리지 않는다.
    pub fn paste(&mut self, text: &str, profile: &str) -> Result<Pasted, dotenv::DotenvError> {
        let mut pasted = Pasted::default();
        for pair in dotenv::parse(text)? {
            let value = Secret::new(pair.value.as_str());
            if let Some(row) = self.rows.iter_mut().find(|r| r.key == pair.name) {
                if row.values.get(profile) != Some(&value) {
                    row.values.insert(profile.to_owned(), value);
                    pasted.changed.push(pair.name);
                }
                continue;
            }
            self.rows.push(EnvRow {
                kind: ValueKind::guess(&pair.name, &pair.value),
                values: BTreeMap::from([(profile.to_owned(), value)]),
                key: pair.name.clone(),
            });
            pasted.added.push(pair.name);
        }
        Ok(pasted)
    }

    // 값은 돌려주지 않는다. 어떤 키가 어느 쪽에만 있거나 값이 다른지만 알린다.
    pub fn diff(&self, left: &str, right: &str) -> Vec<(String, Difference)> {
        self.rows
            .iter()
            .filter_map(|row| {
                let difference = match (row.value(left), row.value(right)) {
                    (Some(_), None) => Difference::OnlyLeft,
                    (None, Some(_)) => Difference::OnlyRight,
                    (Some(a), Some(b)) if a != b => Difference::Different,
                    _ => return None,
                };
                Some((row.key.clone(), difference))
            })
            .collect()
    }

    // 숨김 행은 값 대신 null을 둔다. 어느 프로필에 값이 있는지는 보여 준다.
    pub fn masked(&self) -> serde_json::Value {
        let rows: Vec<serde_json::Value> = self
            .rows
            .iter()
            .map(|row| {
                let values: serde_json::Map<String, serde_json::Value> = row
                    .values
                    .iter()
                    .map(|(profile, value)| {
                        let shown = if row.kind.concealed() {
                            serde_json::Value::Null
                        } else {
                            value.expose().into()
                        };
                        (profile.clone(), shown)
                    })
                    .collect();
                serde_json::json!({ "key": row.key, "type": row.kind, "values": values })
            })
            .collect();
        serde_json::json!({ "rows": rows })
    }

    pub fn pairs(&self, profile: &str) -> Vec<(&str, &Secret)> {
        self.rows
            .iter()
            .filter_map(|row| row.value(profile).map(|v| (row.key.as_str(), v)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Difference, EnvTable, ValueKind};

    #[test]
    fn guesses_kinds_from_names_and_values() {
        assert_eq!(
            ValueKind::guess("STRIPE_SECRET_KEY", "sk_test_x"),
            ValueKind::Secret
        );
        assert_eq!(ValueKind::guess("GITHUB_TOKEN", "123"), ValueKind::Secret);
        assert_eq!(ValueKind::guess("PORT", "5432"), ValueKind::Number);
        assert_eq!(ValueKind::guess("DEBUG", "true"), ValueKind::Boolean);
        assert_eq!(
            ValueKind::guess("API_BASE", "https://example.test"),
            ValueKind::Url
        );
        assert_eq!(
            ValueKind::guess("DATABASE_URL", "postgres://u:p@db.test/app"),
            ValueKind::Secret
        );
        assert_eq!(ValueKind::guess("FLAGS", r#"{"a":1}"#), ValueKind::Json);
        assert_eq!(ValueKind::guess("SOMETHING", "opaque"), ValueKind::Secret);
        assert_eq!(ValueKind::guess("NEXT_PUBLIC_NAME", "demo"), ValueKind::Text);
    }

    #[test]
    fn paste_profiles_and_diff() -> Result<(), super::dotenv::DotenvError> {
        let mut table = EnvTable::default();
        let first = table.paste("A=1\nTOKEN=dev\nONLY_DEV=x\n", "default")?;
        assert_eq!(first.added, ["A", "TOKEN", "ONLY_DEV"]);
        let second = table.paste("TOKEN=prod\nA=1\nONLY_PROD=y\n", "prod")?;
        assert_eq!(second.added, ["ONLY_PROD"]);
        assert_eq!(second.changed, ["TOKEN", "A"]);
        assert_eq!(table.profiles(), ["default", "prod"]);
        assert_eq!(
            table
                .row("TOKEN")
                .and_then(|r| r.value("staging"))
                .map(super::Secret::expose),
            Some("dev")
        );
        assert_eq!(
            table.diff("default", "prod"),
            [
                ("TOKEN".to_owned(), Difference::Different),
                ("ONLY_PROD".to_owned(), Difference::OnlyRight)
            ]
        );
        let round = EnvTable::parse(table.to_value().expose());
        assert_eq!(round.as_ref(), Some(&table));
        assert!(!format!("{table:?}").contains("\"dev\""));
        Ok(())
    }
}
