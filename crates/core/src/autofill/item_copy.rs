use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::passkey;
use super::provider_texts::insertable;
use crate::items::layout;
use crate::model::{ItemId, Secret, State};
use crate::registry::{Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub item: ItemId,
    pub field: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub text: Secret,
    pub concealed: bool,
}

// 확장 팝업에서 아무 항목의 칸이나 복사한다. 사이트와 상관이 없으므로 매번 맥에서 Touch ID로 확인한다.
#[query(
    id = "autofill.item-copy",
    summary = "Hand the browser popup one field's value to copy, after Touch ID",
    access = "reveal"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Output, OpError> {
    let item = state
        .item(&input.item)
        .filter(|i| i.trashed_ms.is_none())
        .ok_or_else(|| OpError::NotFound(input.item.clone()))?;
    let spec = layout::spec(item)?;
    let field = layout::ordered(item, spec)
        .into_iter()
        .find(|f| f.id == input.field && insertable(f.kind))
        .ok_or_else(|| OpError::UnknownField {
            item_type: spec.id.into(),
            field: input.field.clone(),
        })?;
    passkey::verified("autofill.item-copy", env)?;
    Ok(Output {
        text: field.field.value.clone(),
        concealed: field.concealed,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::apply;
    use crate::model::State;
    use crate::registry::{Caller, Env, OpError};

    #[test]
    fn copies_only_after_approval() {
        let mut state = State::default();
        let created = apply(
            &mut state,
            &crate::items::create::SPEC,
            json!({ "type": "login", "title": "GitHub", "fields": { "username": "octo", "password": "fake-pass" } }),
        )
        .unwrap_or_default();
        let id = created["id"].clone();
        let input = json!({ "item": id, "field": "password" });
        let denied = super::SPEC.run(&state, input.clone(), &Env::fixed(Caller::Human));
        assert!(matches!(denied, Err(OpError::NeedsApproval(_))));
        let approved = Env {
            approved: true,
            ..Env::fixed(Caller::Human)
        };
        let copied = super::SPEC
            .run(&state, input, &approved)
            .map_or_else(|_| serde_json::Value::Null, |o| o.output);
        assert_eq!(copied["text"], json!("fake-pass"));
        assert_eq!(copied["concealed"], json!(true));
    }
}
