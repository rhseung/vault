use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::{fill, layout};
use crate::crypto::SealedLink;
use crate::model::{DEFAULT_PROFILE, EnvTable, ItemId, State};
use crate::registry::{Env, FieldKind, OpError};

const MAX_HOURS: u32 = 30 * 24;
const HOUR_MS: u64 = 60 * 60 * 1000;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
    // 1시간에서 30일 사이.
    pub hours: u32,
}

// 레코드 ID와 암호문은 CloudKit 공개 DB에 올리고, fragment는 링크의 # 뒤에만 넣는다.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub record: String,
    pub sealed: String,
    pub fragment: String,
    pub expires_ms: u64,
}

#[derive(Serialize)]
struct Shared<'a> {
    v: u8,
    #[serde(rename = "type")]
    item_type: &'a str,
    title: &'a str,
    expires_ms: u64,
    fields: Vec<SharedField>,
}

#[derive(Serialize)]
struct SharedField {
    label: String,
    lines: Vec<String>,
    concealed: bool,
}

// 패스키, 파일, 복구 코드 묶음은 웹 페이지에서 쓸 수 없어 뺀다.
fn shareable(kind: FieldKind) -> bool {
    !matches!(
        kind,
        FieldKind::Passkey | FieldKind::File | FieldKind::Reference | FieldKind::RecoveryCodes
    )
}

// 받는 사람이 그대로 옮겨 쓸 수 있게 숨김 값도 풀어 둔다. env 묶음은 숨김 행까지 KEY=값으로.
fn lines(kind: FieldKind, raw: &str) -> Vec<String> {
    if kind == FieldKind::KeyValue {
        return EnvTable::parse(raw).map_or_default(|table| {
            table
                .rows
                .iter()
                .filter_map(|row| {
                    row.value(DEFAULT_PROFILE)
                        .map(|v| format!("{}={}", row.key, v.expose()))
                })
                .collect()
        });
    }
    let shown = fill::display(kind, raw);
    if !shown.is_empty() {
        return shown;
    }
    if raw.is_empty() {
        Vec::new()
    } else {
        vec![raw.to_owned()]
    }
}

#[query(
    id = "item.share-link",
    summary = "Seal an item for a link that expires",
    access = "reveal"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Output, OpError> {
    if !(1..=MAX_HOURS).contains(&input.hours) {
        return Err(OpError::Invalid(format!("hours must be 1 to {MAX_HOURS}")));
    }
    let item = state
        .item(&input.id)
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    let spec = layout::spec(item)?;
    let expires_ms = env.now_ms.saturating_add(u64::from(input.hours) * HOUR_MS);
    let fields = layout::ordered(item, spec)
        .into_iter()
        .filter(|f| shareable(f.kind))
        .map(|f| SharedField {
            lines: lines(f.kind, f.field.value.expose()),
            label: f.label,
            concealed: f.concealed,
        })
        .filter(|f| !f.lines.is_empty())
        .collect();
    let plain = zeroize::Zeroizing::new(
        serde_json::to_vec(&Shared {
            v: 1,
            item_type: &item.item_type,
            title: &item.title,
            expires_ms,
            fields,
        })
        .map_err(|_| OpError::Output)?,
    );
    let entropy = env
        .entropy
        .bytes()
        .ok_or_else(|| OpError::Invalid("no randomness to make a link".into()))?;
    let link =
        SealedLink::seal(entropy, &plain).map_err(|_| OpError::Invalid("could not seal the link".into()))?;
    Ok(Output {
        fragment: link.fragment(),
        sealed: data_encoding::BASE64.encode(&link.sealed),
        record: link.id,
        expires_ms,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::crypto::SealedLink;
    use crate::registry::{Caller, Entropy, Env};

    #[test]
    fn the_link_holds_values_and_its_expiry() -> Result<(), Box<dyn std::error::Error>> {
        let (state, id) = crate::items::test_support::login();
        let env = Env {
            now_ms: 1_000,
            entropy: Entropy::new([3; 32]),
            ..Env::fixed(Caller::Human)
        };
        let out = super::SPEC
            .run(&state, json!({ "id": id.0, "hours": 24 }), &env)?
            .output;
        let sealed = data_encoding::BASE64.decode(out["sealed"].as_str().unwrap_or_default().as_bytes())?;
        let opened = SealedLink::open(out["fragment"].as_str().unwrap_or_default(), &sealed)?;
        let shared: Value = serde_json::from_slice(&opened)?;
        assert_eq!(shared["title"], "GitHub");
        assert_eq!(shared["expires_ms"], 1_000 + 24 * 3_600_000);
        let password = shared["fields"]
            .as_array()
            .and_then(|f| f.iter().find(|f| f["concealed"] == true))
            .ok_or("no password")?;
        assert_eq!(password["lines"][0], "hunter2");
        assert!(
            super::SPEC
                .run(&state, json!({ "id": id.0, "hours": 0 }), &env)
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn needs_randomness() {
        let (state, id) = crate::items::test_support::login();
        let env = Env::fixed(Caller::Human);
        assert!(
            super::SPEC
                .run(&state, json!({ "id": id.0, "hours": 1 }), &env)
                .is_err()
        );
    }
}
