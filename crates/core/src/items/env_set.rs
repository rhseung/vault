use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::structured;
use crate::env::dotenv;
use crate::model::{Effect, EnvRow, ItemId, Secret, State, ValueKind};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
    pub key: String,
    pub value: Option<Secret>,
    pub profile: Option<String>,
    // secret, text, number, boolean, url, json, file
    #[serde(rename = "type")]
    #[schemars(with = "Option<String>")]
    pub kind: Option<ValueKind>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: ItemId,
    pub key: String,
    pub changed: bool,
}

#[action(
    id = "item.env-set",
    summary = "Set one variable in an environment variable bundle",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    if !dotenv::is_name(&input.key) {
        return Err(OpError::Invalid(format!(
            "{} is not an environment variable name",
            input.key
        )));
    }
    let mut item = state
        .item(&input.id)
        .cloned()
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    let mut table = structured::env_table(&item)?;
    let profile = structured::profile(&item, input.profile.as_deref());
    let before = table.clone();
    if !table.rows.iter().any(|r| r.key == input.key) {
        let kind = input.kind.unwrap_or_else(|| {
            input
                .value
                .as_ref()
                .map_or(ValueKind::Secret, |v| ValueKind::guess(&input.key, v.expose()))
        });
        table.rows.push(EnvRow {
            key: input.key.clone(),
            kind,
            values: BTreeMap::new(),
        });
    }
    if let Some(row) = table.rows.iter_mut().find(|r| r.key == input.key) {
        if let Some(kind) = input.kind {
            row.kind = kind;
        }
        if let Some(value) = input.value {
            row.values.insert(profile, value);
        }
    }
    let changed = table != before;
    let mut effects = Vec::new();
    if changed {
        structured::set(&mut item, "variables", table.to_value());
        item.updated_ms = env.now_ms;
        effects.push(Effect::PutItem(Box::new(item)));
    }
    Ok(Change {
        effects,
        output: Output {
            id: input.id,
            key: input.key,
            changed,
        },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::apply;
    use crate::model::State;

    #[test]
    fn sets_per_profile_values_and_kinds() {
        let mut state = State::default();
        let id = crate::items::test_support::bundle(&mut state);
        let set = apply(
            &mut state,
            &super::SPEC,
            json!({ "id": id, "key": "API_URL", "value": "https://dev.example.test" }),
        );
        assert_eq!(set.map(|o| o["changed"].clone()), Some(json!(true)));
        apply(
            &mut state,
            &super::SPEC,
            json!({ "id": id, "key": "API_URL", "value": "https://example.test", "profile": "prod" }),
        );
        let diff = apply(
            &mut state,
            &crate::items::env_diff::SPEC,
            json!({ "id": id, "left": "default", "right": "prod" }),
        );
        assert_eq!(
            diff.map(|o| o["differences"].clone()),
            Some(json!([{ "key": "API_URL", "difference": "different" }]))
        );
        let same = apply(
            &mut state,
            &super::SPEC,
            json!({ "id": id, "key": "API_URL", "value": "https://example.test", "profile": "prod" }),
        );
        assert_eq!(same.map(|o| o["changed"].clone()), Some(json!(false)));
        assert!(apply(&mut state, &super::SPEC, json!({ "id": id, "key": "1BAD" })).is_none());
    }
}
