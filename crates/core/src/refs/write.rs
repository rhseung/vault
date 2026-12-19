use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::read::locate;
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::login;
    use crate::registry::{Caller, Env, OpError};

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
