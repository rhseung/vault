use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::read::{find_item, locate};
use crate::items::structured;
use crate::model::{Effect, ItemId, Secret, State};
use crate::registry::{Address, Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    #[serde(rename = "ref")]
    pub reference: String,
    pub value: Secret,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub item: ItemId,
    pub field: String,
}

#[action(
    id = "ref.write",
    summary = "Replace the value a vault:// reference points to",
    access = "destroy"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let address = Address::parse(&input.reference).map_err(|_| OpError::Input)?;
    if let Some(change) = write_variable(state, &address, &input.value, env)? {
        return Ok(change);
    }
    let (item, field) = locate(state, &address)?;
    let mut item = item.clone();
    let slot = item
        .fields
        .get_mut(&field)
        .ok_or_else(|| OpError::Unresolved(address.to_string()))?;
    slot.value = input.value;
    item.updated_ms = env.now_ms;
    Ok(Change {
        output: Output {
            item: item.id.clone(),
            field,
        },
        effects: vec![Effect::PutItem(Box::new(item))],
    })
}

// env 묶음의 이미 있는 변수는 `KEY` 또는 `KEY@프로필` 주소로 바꾼다. 새 변수는 item.env-set으로 만든다.
fn write_variable(
    state: &State,
    address: &Address,
    value: &Secret,
    env: &Env,
) -> Result<Option<Change<Output>>, OpError> {
    let Some(name) = &address.field else {
        return Ok(None);
    };
    if !address.vault.eq_ignore_ascii_case(state.vault()) {
        return Ok(None);
    }
    let Some(item) = find_item(state, &address.item)? else {
        return Ok(None);
    };
    if item.item_type != "env-bundle" || item.fields.contains_key(name.as_str()) {
        return Ok(None);
    }
    let (key, wanted) = name
        .split_once('@')
        .map_or((name.as_str(), None), |(k, p)| (k, Some(p)));
    let mut table = structured::env_table(item)?;
    let profile = structured::profile(item, wanted);
    let Some(row) = table.rows.iter_mut().find(|r| r.key == key) else {
        return Ok(None);
    };
    row.values.insert(profile, value.clone());
    let mut item = item.clone();
    structured::set(&mut item, "variables", table.to_value());
    item.updated_ms = env.now_ms;
    Ok(Some(Change {
        output: Output {
            item: item.id.clone(),
            field: "variables".into(),
        },
        effects: vec![Effect::PutItem(Box::new(item))],
    }))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::login;
    use crate::registry::{Caller, Env, OpError};

    #[test]
    fn replaces_an_env_variable_for_one_profile() {
        use crate::items::test_support::{apply, bundle};
        use crate::model::State;

        let mut state = State::default();
        let id = bundle(&mut state);
        apply(
            &mut state,
            &crate::items::env_paste::SPEC,
            json!({ "id": id, "text": "API_TOKEN=old\n" }),
        );
        let written = apply(
            &mut state,
            &super::SPEC,
            json!({ "ref": "vault://personal/shop/API_TOKEN@prod", "value": "new" }),
        );
        assert!(written.is_some());
        let read = |r: &str| {
            crate::refs::read::SPEC
                .run(&state, json!({ "ref": r }), &Env::fixed(Caller::Human))
                .map(|o| o.output["value"].clone())
                .ok()
        };
        assert_eq!(read("vault://personal/shop/API_TOKEN"), Some(json!("old")));
        assert_eq!(read("vault://personal/shop/API_TOKEN@prod"), Some(json!("new")));
    }

    #[test]
    fn replaces_the_referenced_field() {
        let (mut state, _) = login();
        let input = json!({ "ref": "vault://personal/GitHub/password", "value": "rotated" });
        let outcome = super::SPEC.run(&state, input, &Env::fixed(Caller::Human));
        for effect in outcome.iter().flat_map(|o| &o.effects) {
            state.apply(effect);
        }
        let read = crate::refs::read::SPEC.run(
            &state,
            json!({ "ref": "vault://personal/GitHub/password" }),
            &Env::fixed(Caller::Human),
        );
        assert_eq!(read.ok().map(|o| o.output), Some(json!({ "value": "rotated" })));
        assert!(state.items().all(|i| i.fields.len() >= 2));
        let missing = super::SPEC.run(
            &state,
            json!({ "ref": "vault://personal/Nope/password", "value": "x" }),
            &Env::fixed(Caller::Human),
        );
        assert!(matches!(missing, Err(OpError::Unresolved(_))));
    }
}
