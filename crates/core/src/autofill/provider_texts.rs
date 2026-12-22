use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use crate::items::layout;
use crate::model::{ItemId, State};
use crate::registry::{Env, FieldKind, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub items: Vec<TextItem>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct TextItem {
    pub item: ItemId,
    pub title: String,
    #[serde(rename = "type")]
    pub item_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    pub fields: Vec<TextField>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct TextField {
    pub id: String,
    pub label: String,
    pub concealed: bool,
}

// 값 대신 칸 이름만 준다. 고른 칸의 값은 autofill.provider-text가 넘긴다.
#[query(
    id = "autofill.provider-texts",
    summary = "List the fields the system can insert as plain text",
    access = "read"
)]
pub fn run(state: &State, _input: Input, _env: &Env) -> Result<Output, OpError> {
    let mut items: Vec<TextItem> = state
        .items()
        .filter(|item| item.trashed_ms.is_none())
        .filter_map(|item| {
            let spec = layout::spec(item).ok()?;
            let fields: Vec<TextField> = layout::ordered(item, spec)
                .into_iter()
                .filter(|f| insertable(f.kind) && !f.field.value.expose().trim().is_empty())
                .map(|f| TextField {
                    id: f.id.to_owned(),
                    label: f.label,
                    concealed: f.concealed,
                })
                .collect();
            (!fields.is_empty()).then(|| TextItem {
                item: item.id.clone(),
                title: item.title.clone(),
                item_type: item.item_type.clone(),
                color: item.color.clone(),
                fields,
            })
        })
        .collect();
    items.sort_by(|a, b| a.title.cmp(&b.title));
    Ok(Output { items })
}

// 값이 그대로 글자로 들어가는 칸만. 구조가 있는 칸(이름, 주소, OTP 설정)은 글자로 넣으면 뜻이 없다.
pub(crate) fn insertable(kind: FieldKind) -> bool {
    !matches!(
        kind,
        FieldKind::Totp
            | FieldKind::RecoveryCodes
            | FieldKind::Passkey
            | FieldKind::File
            | FieldKind::KeyValue
            | FieldKind::Reference
            | FieldKind::Boolean
            | FieldKind::Name
            | FieldKind::Address
    )
}
