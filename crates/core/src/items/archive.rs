use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use crate::model::{Effect, ItemId, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
    // false면 보관함에서 꺼낸다.
    #[serde(default = "yes")]
    pub archived: bool,
}

const fn yes() -> bool {
    true
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: ItemId,
    pub archived_ms: Option<u64>,
}

#[action(
    id = "item.archive",
    summary = "Archive an item, or take it out of the archive",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let mut item = state
        .item(&input.id)
        .cloned()
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    if item.trashed_ms.is_some() {
        return Err(OpError::Input);
    }
    if item.archived_ms.is_some() == input.archived {
        return Ok(Change {
            effects: Vec::new(),
            output: Output {
                id: input.id,
                archived_ms: item.archived_ms,
            },
        });
    }
    item.archived_ms = input.archived.then_some(env.now_ms);
    item.updated_ms = env.now_ms;
    let archived_ms = item.archived_ms;
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(item))],
        output: Output {
            id: input.id,
            archived_ms,
        },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::{apply, login};
    use crate::model::State;
    use crate::registry::{Caller, Env};

    fn count(state: &State, input: serde_json::Value, op: &crate::registry::OpSpec) -> usize {
        op.run(state, input, &Env::fixed(Caller::Human))
            .map_or(0, |o| o.output["items"].as_array().map_or(0, Vec::len))
    }

    #[test]
    fn archived_items_leave_lists_and_autofill() {
        let (mut state, id) = login();
        assert!(apply(&mut state, &super::SPEC, json!({ "id": id })).is_some());
        assert_eq!(count(&state, json!({}), &crate::items::list::SPEC), 0);
        assert_eq!(
            count(&state, json!({ "archived": true }), &crate::items::list::SPEC),
            1
        );
        assert_eq!(
            count(&state, json!({}), &crate::autofill::provider_texts::SPEC),
            0
        );
        assert!(apply(&mut state, &super::SPEC, json!({ "id": id, "archived": false })).is_some());
        assert_eq!(count(&state, json!({}), &crate::items::list::SPEC), 1);
    }
}
