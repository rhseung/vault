use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::layout;
use crate::model::{Effect, ItemId, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub item: ItemId,
    pub field: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {}

#[action(
    id = "item.remove-field",
    summary = "Remove a field from an item",
    access = "destroy"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let mut item = state
        .item(&input.item)
        .cloned()
        .ok_or_else(|| OpError::NotFound(input.item.clone()))?;
    let spec = layout::spec(&item)?;
    layout::materialize(&mut item, spec);
    if item.fields.remove(&input.field).is_none() {
        return Err(OpError::UnknownField {
            item_type: spec.id.into(),
            field: input.field,
        });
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

    use crate::items::test_support::{fields_in_order, login};
    use crate::registry::{Caller, Env};

    #[test]
    fn removes_one_field() {
        let (state, id) = login();
        let outcome = super::SPEC.run(
            &state,
            json!({ "item": id, "field": "username" }),
            &Env::fixed(Caller::Human),
        );
        let effect = outcome.ok().and_then(|o| o.effects.into_iter().next());
        assert_eq!(fields_in_order(effect.as_ref()), ["비밀번호"]);
    }
}
