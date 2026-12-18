use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::layout;
use crate::model::{Effect, ItemId, Secret, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub item: ItemId,
    pub field: String,
    pub value: Option<Secret>,
    pub label: Option<String>,
    pub kind: Option<String>,
    pub concealed: Option<bool>,
    pub reauth: Option<bool>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {}

#[action(
    id = "item.edit-field",
    summary = "Change a field's value, label, kind or protection",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let mut item = state
        .item(&input.item)
        .cloned()
        .ok_or_else(|| OpError::NotFound(input.item.clone()))?;
    let spec = layout::spec(&item)?;
    layout::materialize(&mut item, spec);
    if let Some(kind) = &input.kind {
        layout::check_kind(kind)?;
    }
    let field = item
        .fields
        .get_mut(&input.field)
        .ok_or_else(|| OpError::UnknownField {
            item_type: spec.id.into(),
            field: input.field.clone(),
        })?;
    if let Some(value) = input.value {
        field.value = value;
    }
    if let Some(label) = input.label {
        field.label = Some(label);
    }
    if let Some(kind) = input.kind {
        field.kind = Some(kind);
    }
    if let Some(concealed) = input.concealed {
        field.concealed = Some(concealed);
    }
    if let Some(reauth) = input.reauth {
        field.reauth = reauth;
    }
    item.updated_ms = env.now_ms;
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(item))],
        output: Output {},
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::{login, put};
    use crate::registry::{Caller, Env, OpError};

    #[test]
    fn relabels_and_protects_a_template_field() {
        let (state, id) = login();
        let input =
            json!({ "item": id, "field": "username", "label": "Email", "concealed": true, "reauth": true });
        let outcome = super::SPEC.run(&state, input, &Env::fixed(Caller::Human));
        let effect = outcome.ok().and_then(|o| o.effects.into_iter().next());
        let field = put(effect.as_ref()).and_then(|item| item.fields.get("username").cloned());
        assert!(
            field.is_some_and(|f| f.label.as_deref() == Some("Email")
                && f.concealed == Some(true)
                && f.reauth)
        );
    }

    #[test]
    fn rejects_missing_fields() {
        let (state, id) = login();
        let input = json!({ "item": id, "field": "nope", "label": "x" });
        let outcome = super::SPEC.run(&state, input, &Env::fixed(Caller::Human));
        assert!(matches!(outcome, Err(OpError::UnknownField { .. })));
    }
}
