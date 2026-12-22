use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::{Field, Item, ItemId, SETTINGS_ID, SETTINGS_TYPE, State};
use crate::registry::{OpError, fill_kinds};

const FIELD_KIND: &str = "site-rule";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "fill", rename_all = "kebab-case")]
pub enum Target {
    Never,
    Kind { kind: String },
    Field { item: ItemId, field: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SiteRule {
    pub host: String,
    pub signature: String,
    #[serde(flatten)]
    pub target: Target,
}

pub fn host(raw: &str) -> Result<String, OpError> {
    let host = raw.trim().trim_end_matches('.').to_lowercase();
    if host.is_empty() || host.contains(char::is_whitespace) || host.contains('/') {
        return Err(OpError::Invalid("host must be a bare host name".into()));
    }
    Ok(host)
}

pub fn signature(raw: &str) -> Result<String, OpError> {
    let signature = raw.trim();
    if signature.is_empty() {
        return Err(OpError::Invalid("signature is empty".into()));
    }
    Ok(signature.to_owned())
}

// 규칙 하나가 설정 항목의 필드 하나다. 키를 사이트와 칸으로 정해 두 기기가 같은 칸을 배우면 필드 단위 병합으로 하나가 된다.
fn key(host: &str, signature: &str) -> String {
    format!("site {host} {signature}")
}

pub fn settings(state: &State, now_ms: u64) -> Item {
    state
        .settings()
        .cloned()
        .unwrap_or_else(|| Item::new(ItemId(SETTINGS_ID.to_owned()), SETTINGS_TYPE, "Settings", now_ms))
}

pub fn put(settings: &mut Item, rule: &SiteRule) -> Result<(), OpError> {
    let json = serde_json::to_string(rule).map_err(|_| OpError::Output)?;
    let mut field = Field::new(json);
    field.kind = Some(FIELD_KIND.to_owned());
    settings.fields.insert(key(&rule.host, &rule.signature), field);
    Ok(())
}

pub fn remove(settings: &mut Item, host: &str, signature: Option<&str>) -> usize {
    let before = settings.fields.len();
    settings.fields.retain(|key, field| {
        field.kind.as_deref() != Some(FIELD_KIND)
            || match signature {
                Some(signature) => *key != self::key(host, signature),
                None => !key.starts_with(&format!("site {host} ")),
            }
    });
    before - settings.fields.len()
}

pub fn all(state: &State) -> Vec<SiteRule> {
    state
        .settings()
        .into_iter()
        .flat_map(|s| s.fields.values())
        .filter(|f| f.kind.as_deref() == Some(FIELD_KIND))
        .filter_map(|f| serde_json::from_str(f.value.expose()).ok())
        .collect()
}

const NEVER_SAVE: &str = "never-save";

// 저장하지 않을 사이트도 설정 항목의 필드 하나다. 키가 호스트라 두 기기에서 같은 사이트를 고르면 하나로 합쳐진다.
pub fn set_never_save(settings: &mut Item, host: &str, never: bool) {
    let key = format!("{NEVER_SAVE} {host}");
    if never {
        let mut field = Field::new(host);
        field.kind = Some(NEVER_SAVE.to_owned());
        settings.fields.insert(key, field);
    } else {
        settings.fields.remove(&key);
    }
}

pub fn never_save(state: &State) -> Vec<String> {
    state
        .settings()
        .into_iter()
        .flat_map(|s| s.fields.values())
        .filter(|f| f.kind.as_deref() == Some(NEVER_SAVE))
        .map(|f| f.value.expose().to_owned())
        .collect()
}

const PREFERENCE: &str = "preference";

// 기기마다가 아니라 금고에 묶인 자동완성 설정. 확장과 맥 앱이 같은 값을 본다.
pub fn preference(state: &State, name: &str) -> Option<String> {
    state
        .settings()
        .and_then(|s| s.fields.get(&format!("{PREFERENCE} {name}")))
        .map(|f| f.value.expose().to_owned())
}

pub fn set_preference(settings: &mut Item, name: &str, value: &str) {
    let mut field = Field::new(value);
    field.kind = Some(PREFERENCE.to_owned());
    settings.fields.insert(format!("{PREFERENCE} {name}"), field);
}

pub fn autosubmit(state: &State) -> bool {
    preference(state, "autosubmit").is_none_or(|v| v == "on")
}

pub fn check(state: &State, target: &Target) -> Result<(), OpError> {
    match target {
        Target::Never => Ok(()),
        Target::Kind { kind } => {
            if fill_kinds().iter().any(|k| k.id == kind) {
                Ok(())
            } else {
                Err(OpError::Invalid(format!("unknown fill kind `{kind}`")))
            }
        }
        Target::Field { item, field } => {
            let found = state.item(item).ok_or_else(|| OpError::NotFound(item.clone()))?;
            if found.fields.contains_key(field) || crate::items::layout::spec(found)?.field(field).is_some() {
                Ok(())
            } else {
                Err(OpError::UnknownField {
                    item_type: found.item_type.clone(),
                    field: field.clone(),
                })
            }
        }
    }
}
