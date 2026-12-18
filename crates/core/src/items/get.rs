use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use crate::model::{ItemId, State};
use crate::registry::{self, Env, FieldKind, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: ItemId,
    #[serde(rename = "type")]
    pub item_type: String,
    pub title: String,
    pub fields: Vec<FieldView>,
}

// 숨김 필드는 사람에게도 값 없이 보낸다. 값은 reveal 권한이 있는 동작으로만 꺼낸다.
#[derive(Debug, Serialize, JsonSchema)]
pub struct FieldView {
    pub id: String,
    #[schemars(with = "String")]
    pub kind: FieldKind,
    pub value: Option<String>,
}

#[query(
    id = "item.get",
    summary = "Show an item without its concealed values",
    access = "read"
)]
pub fn run(state: &State, input: Input, _env: &Env) -> Result<Output, OpError> {
    let item = state
        .item(&input.id)
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    let spec = registry::item_type(&item.item_type)
        .ok_or_else(|| OpError::UnknownItemType(item.item_type.clone()))?;
    let fields = spec
        .fields
        .iter()
        .filter_map(|field| {
            let value = item.fields.get(field.id)?;
            Some(FieldView {
                id: field.id.into(),
                kind: field.kind,
                value: (!field.kind.concealed()).then(|| value.expose().to_owned()),
            })
        })
        .collect();
    Ok(Output {
        id: item.id.clone(),
        item_type: item.item_type.clone(),
        title: item.title.clone(),
        fields,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::model::State;
    use crate::registry::{Caller, Env};

    #[test]
    fn hides_concealed_values() {
        let env = Env::fixed(Caller::Agent {
            name: "claude-code".into(),
        });
        let mut state = State::default();
        let created = crate::items::create::SPEC.run(
            &state,
            json!({ "type": "login", "title": "GitHub", "fields": { "username": "octo", "password": "hunter2" } }),
            &Env { approved: true, ..env.clone() },
        );
        for effect in created.iter().flat_map(|o| &o.effects) {
            state.apply(effect);
        }
        let output = super::SPEC
            .run(&state, json!({ "id": env.fresh_id() }), &env)
            .map(|o| o.output);
        let text = output.map_or_default(|v| v.to_string());
        assert!(text.contains("octo"));
        assert!(!text.contains("hunter2"));
    }
}
