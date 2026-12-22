use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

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
}

#[query(
    id = "autofill.provider-text",
    summary = "Give the system one field's value to insert as text",
    access = "reveal"
)]
pub fn run(state: &State, input: Input, _env: &Env) -> Result<Output, OpError> {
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
    Ok(Output {
        text: field.field.value.clone(),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::apply;
    use crate::model::State;
    use crate::registry::{Caller, Env};

    #[test]
    fn lists_field_names_and_hands_out_one_value() {
        let mut state = State::default();
        let created = apply(
            &mut state,
            &crate::items::create::SPEC,
            json!({ "type": "login", "title": "GitHub", "fields": {
                "username": "octo",
                "password": "fake-password",
                "otp": "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP",
            }}),
        )
        .unwrap_or_default();
        let id = created["id"].as_str().unwrap_or_default().to_owned();
        let env = Env::fixed(Caller::Human);
        let listed = crate::autofill::provider_texts::SPEC
            .run(&state, json!({}), &env)
            .map_or_else(|_| serde_json::Value::Null, |o| o.output);
        let fields: Vec<&str> = listed["items"][0]["fields"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| f["id"].as_str())
            .collect();
        assert!(fields.contains(&"username") && fields.contains(&"password"));
        assert!(!fields.contains(&"otp"));
        assert!(!listed.to_string().contains("fake-password"));
        let out = super::SPEC
            .run(&state, json!({ "item": id, "field": "password" }), &env)
            .map_or_else(|_| serde_json::Value::Null, |o| o.output);
        assert_eq!(out["text"], "fake-password");
        let otp = super::SPEC.run(&state, json!({ "item": id, "field": "otp" }), &env);
        assert!(otp.is_err());
    }
}
