use std::sync::{Arc, Mutex};

use serde_json::Value;
use vault_core::crypto::KeyBundle;
use vault_core::model::{Clock, Effect, Item, State};
use vault_core::registry::{self, Caller, Env, FieldSpec, ItemTypeSpec, OpError, OpKind, Text};
use vault_core::sync::record::RecordType;

mod attachment;
mod backup;
mod browser;
mod cxp;
mod emergency;
mod file_import;
mod generate;
mod recovery;
mod share;
mod site_icon;
mod sync;
mod two_factor;
mod url_match;

uniffi::setup_scaffolding!();

pub use sync::{Received, SealedItem};

#[derive(Debug, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum CoreError {
    #[error("unknown operation `{0}`")]
    UnknownOp(String),
    #[error("input is not valid JSON")]
    InputJson,
    #[error("{0}")]
    Op(String),
    #[error("needs approval")]
    NeedsApproval,
    #[error("the core state lock was poisoned")]
    Poisoned,
    #[error("item bytes could not be read")]
    ItemCodec,
    #[error("the vault is locked")]
    Locked,
    #[error("no such item")]
    NotFound,
}

impl From<OpError> for CoreError {
    fn from(error: OpError) -> Self {
        match error {
            OpError::NeedsApproval(_) => Self::NeedsApproval,
            other => Self::Op(other.to_string()),
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct LocalizedText {
    pub ko: String,
    pub en: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FieldInfo {
    pub id: String,
    pub kind: String,
    pub fill: Option<String>,
    pub label: LocalizedText,
    pub section: Option<String>,
    pub concealed: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SectionInfo {
    pub id: String,
    pub label: LocalizedText,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ItemTypeInfo {
    pub id: String,
    pub icon: String,
    pub name: LocalizedText,
    pub sections: Vec<SectionInfo>,
    pub fields: Vec<FieldInfo>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct OpInfo {
    pub id: String,
    pub summary: String,
    pub is_query: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct RecordTypeInfo {
    pub name: String,
    pub fields: Vec<String>,
}

#[derive(Debug, Clone, uniffi::Enum)]
pub enum CallerInfo {
    Human,
    Agent { name: String },
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct EnvInfo {
    pub now_ms: u64,
    pub device: String,
    pub seed: Vec<u8>,
    pub caller: CallerInfo,
    pub approved: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct Outcome {
    pub effects_json: Vec<String>,
    pub output_json: String,
}

#[uniffi::export]
#[must_use]
pub fn core_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

#[uniffi::export]
#[must_use]
pub fn item_types() -> Vec<ItemTypeInfo> {
    registry::item_types().iter().map(item_type_info).collect()
}

// 사이트 규칙 화면에서 채울 종류를 사람이 읽는 이름으로 보인다. 키워드 첫 낱말이 대표 이름이다.
#[uniffi::export]
#[must_use]
pub fn fill_kind_name(kind: &str) -> String {
    registry::fill_kinds()
        .iter()
        .find(|k| k.id == kind)
        .and_then(|k| k.ko.first())
        .map_or_else(|| kind.to_owned(), |name| (*name).to_owned())
}

// VaultKit의 CloudKit 스키마 상수가 코어와 어긋나지 않는지 Swift 테스트가 이것과 비교한다.
#[uniffi::export]
#[must_use]
pub fn record_types() -> Vec<RecordTypeInfo> {
    RecordType::ALL
        .iter()
        .map(|t| RecordTypeInfo {
            name: t.name().to_owned(),
            fields: t.fields().iter().map(|f| f.name.to_owned()).collect(),
        })
        .collect()
}

#[uniffi::export]
#[must_use]
pub fn zone_name(vault: &str) -> String {
    vault_core::sync::record::zone_name(vault)
}

#[uniffi::export]
#[must_use]
pub fn ops() -> Vec<OpInfo> {
    registry::ops()
        .iter()
        .map(|spec| OpInfo {
            id: spec.id.to_owned(),
            summary: spec.summary.to_owned(),
            is_query: spec.kind == OpKind::Query,
        })
        .collect()
}

#[derive(Debug, Default, uniffi::Object)]
pub struct Core {
    state: Mutex<State>,
    clock: Mutex<Option<Clock>>,
    // 공유 금고마다 Core를 하나씩 두되 키 묶음은 함께 쓴다. 하나를 잠그면 모두 잠기고, 금고 키를 바꾸면 모두 본다.
    keys: Arc<Mutex<Option<KeyBundle>>>,
}

#[uniffi::export]
impl Core {
    #[uniffi::constructor]
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The effects are applied to the in-memory state before returning; the caller still persists them.
    ///
    /// # Errors
    /// The op is unknown, the input is not JSON, or the op itself fails.
    pub fn run(&self, op: String, input_json: &str, env: EnvInfo) -> Result<Outcome, CoreError> {
        let spec = registry::op(&op).ok_or(CoreError::UnknownOp(op))?;
        let input: Value = serde_json::from_str(input_json).map_err(|_| CoreError::InputJson)?;
        let env = self.env(env)?;
        let mut state = self.state.lock().map_err(|_| CoreError::Poisoned)?;
        let outcome = spec.run(&state, input, &env)?;
        let effects_json = outcome
            .effects
            .iter()
            .map(effect_json)
            .collect::<Result<_, _>>()?;
        for effect in &outcome.effects {
            state.apply(effect);
        }
        Ok(Outcome {
            effects_json,
            output_json: outcome.output.to_string(),
        })
    }

    /// For `serverRecordChanged`: both sides are item CBOR from `ItemRecord::open`. The result is what to send back.
    ///
    /// # Errors
    /// Either side is not item CBOR.
    pub fn merge_items(&self, local: &[u8], server: &[u8]) -> Result<Vec<u8>, CoreError> {
        let local = Item::from_cbor(local).map_err(|_| CoreError::ItemCodec)?;
        let server = Item::from_cbor(server).map_err(|_| CoreError::ItemCodec)?;
        if let Some(clock) = self.clock.lock().map_err(|_| CoreError::Poisoned)?.as_mut() {
            for at in server.observed() {
                clock.observe(at);
            }
        }
        let merged = vault_core::sync::merge::merge(&local, &server);
        let bytes = merged.to_cbor().map_err(|_| CoreError::ItemCodec)?;
        Ok(bytes.to_vec())
    }
}

impl Core {
    fn env(&self, env: EnvInfo) -> Result<Env, CoreError> {
        let mut seed = [0u8; 16];
        for (slot, byte) in seed.iter_mut().zip(env.seed) {
            *slot = byte;
        }
        let mut clock = self.clock.lock().map_err(|_| CoreError::Poisoned)?;
        let clock = clock.get_or_insert_with(|| Clock::new(env.device.clone()));
        Ok(Env {
            now_ms: env.now_ms,
            hlc: clock.tick(env.now_ms),
            device: env.device,
            seed,
            entropy: entropy(),
            caller: match env.caller {
                CallerInfo::Human => Caller::Human,
                CallerInfo::Agent { name } => Caller::Agent { name },
            },
            approved: env.approved,
        })
    }
}

fn entropy() -> vault_core::registry::Entropy {
    let mut bytes = zeroize::Zeroizing::new([0u8; 32]);
    if getrandom::fill(bytes.as_mut()).is_err() {
        return vault_core::registry::Entropy::default();
    }
    vault_core::registry::Entropy::new(*bytes)
}

fn effect_json(effect: &Effect) -> Result<String, CoreError> {
    serde_json::to_string(effect).map_err(|_| CoreError::Op(OpError::Output.to_string()))
}

fn item_type_info(spec: &ItemTypeSpec) -> ItemTypeInfo {
    ItemTypeInfo {
        id: spec.id.to_owned(),
        icon: spec.icon.to_owned(),
        name: localized(&spec.name),
        sections: spec
            .sections
            .iter()
            .map(|s| SectionInfo {
                id: s.id.to_owned(),
                label: localized(&s.label),
            })
            .collect(),
        fields: spec.fields.iter().map(field_info).collect(),
    }
}

fn field_info(field: &FieldSpec) -> FieldInfo {
    FieldInfo {
        id: field.id.to_owned(),
        kind: serde_json::to_value(field.kind)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default(),
        fill: field.fill.map(str::to_owned),
        label: localized(&field.label),
        section: field.section.map(str::to_owned),
        concealed: field.kind.concealed(),
    }
}

fn localized(text: &Text) -> LocalizedText {
    LocalizedText {
        ko: text.ko.to_owned(),
        en: text.en.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::{CallerInfo, Core, CoreError, EnvInfo, item_types, ops, record_types};

    fn env(caller: CallerInfo) -> EnvInfo {
        EnvInfo {
            now_ms: 1,
            device: "test".into(),
            seed: vec![7; 16],
            caller,
            approved: false,
        }
    }

    #[test]
    fn exposes_registries() {
        let types = item_types();
        let login = types.iter().find(|t| t.id == "login");
        assert!(login.is_some_and(|t| !t.fields.is_empty() && !t.name.ko.is_empty()));
        assert!(ops().iter().any(|op| op.id == "item.create" && !op.is_query));
        assert!(
            record_types()
                .iter()
                .any(|t| t.name == "Item" && t.fields.contains(&"content".to_owned()))
        );
    }

    #[test]
    fn runs_ops_and_keeps_state() -> Result<(), CoreError> {
        let core = Core::new();
        let created = core.run(
            "item.create".into(),
            r#"{"type":"login","title":"Example"}"#,
            env(CallerInfo::Human),
        )?;
        assert_eq!(created.effects_json.len(), 1);
        assert!(created.output_json.contains("07070707"));
        let fetched = core.run(
            "item.get".into(),
            r#"{"id":"07070707070707070707070707070707"}"#,
            env(CallerInfo::Human),
        )?;
        assert!(fetched.output_json.contains("Example"));
        Ok(())
    }

    #[test]
    fn agents_need_approval_and_errors_stay_flat() {
        let core = Core::new();
        let result = core.run(
            "item.create".into(),
            r#"{"type":"login","title":"x"}"#,
            env(CallerInfo::Agent {
                name: "claude".into(),
            }),
        );
        assert!(matches!(result, Err(CoreError::NeedsApproval)));
        assert!(matches!(
            core.run("nope".into(), "{}", env(CallerInfo::Human)),
            Err(CoreError::UnknownOp(_))
        ));
        assert!(matches!(
            core.run("item.create".into(), "{", env(CallerInfo::Human)),
            Err(CoreError::InputJson)
        ));
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct DeviceSigningKey {
    // 이 기기 키체인에만 둔다.
    pub secret: Vec<u8>,
    pub public: Vec<u8>,
}

// 아이폰·워치가 맥의 승인 요청에 답할 때 쓰는 기기 서명 키(architecture.md 6.3).
/// # Errors
/// The system has no randomness.
#[uniffi::export]
pub fn new_device_signing_key() -> Result<DeviceSigningKey, CoreError> {
    let mut entropy = zeroize::Zeroizing::new([0u8; 32]);
    getrandom::fill(entropy.as_mut()).map_err(|_| CoreError::Op("no randomness".into()))?;
    let (secret, public) = vault_core::sync::remote_approval::device_key(&entropy);
    Ok(DeviceSigningKey {
        secret: secret.to_vec(),
        public: public.to_vec(),
    })
}

/// # Errors
/// The key is not 32 bytes.
#[uniffi::export]
pub fn sign_approval(
    secret: Vec<u8>,
    id: &str,
    approve: bool,
    scope: &str,
    // 비우면 기간 없음
    duration: &str,
    device: &str,
    decided_ms: u64,
) -> Result<String, CoreError> {
    let secret = zeroize::Zeroizing::new(secret);
    let key: [u8; 32] = secret
        .as_slice()
        .try_into()
        .map_err(|_| CoreError::Op("signing key must be 32 bytes".into()))?;
    let key = zeroize::Zeroizing::new(key);
    let answer = vault_core::sync::remote_approval::RemoteAnswer::sign(
        id,
        approve,
        scope,
        (!duration.is_empty()).then_some(duration),
        device,
        decided_ms,
        &key,
    );
    serde_json::to_string(&answer).map_err(|_| CoreError::Op("could not encode the answer".into()))
}
