use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use crate::model::{Effect, ItemId, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: ItemId,
    pub trashed_ms: u64,
}

#[action(id = "item.trash", summary = "Move an item to the trash", access = "write")]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let mut item = state
        .item(&input.id)
        .cloned()
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    if let Some(at) = item.trashed_ms {
        return Ok(Change {
            effects: Vec::new(),
            output: Output {
                id: input.id,
                trashed_ms: at,
            },
        });
    }
    item.trashed_ms = Some(env.now_ms);
    item.updated_ms = env.now_ms;
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(item))],
        output: Output {
            id: input.id,
            trashed_ms: env.now_ms,
        },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::{apply, login};
    use crate::registry::{Caller, Env};

    #[test]
    fn trash_restore_and_purge() {
        let (mut state, id) = login();
        assert!(apply(&mut state, &super::SPEC, json!({ "id": id })).is_some());
        let listed = |state: &crate::model::State, trashed: bool| {
            crate::items::list::SPEC
                .run(state, json!({ "trashed": trashed }), &Env::fixed(Caller::Human))
                .map_or_default(|o| o.output["items"].as_array().map_or(0, Vec::len))
        };
        assert_eq!((listed(&state, false), listed(&state, true)), (0, 1));
        let read = crate::refs::read::SPEC.run(
            &state,
            json!({ "ref": "vault://personal/GitHub/password" }),
            &Env::fixed(Caller::Human),
        );
        assert!(read.is_err());
        assert!(apply(&mut state, &crate::items::restore::SPEC, json!({ "id": id })).is_some());
        assert_eq!(listed(&state, false), 1);
        assert!(apply(&mut state, &super::SPEC, json!({ "id": id })).is_some());
        let emptied = apply(&mut state, &crate::items::empty_trash::SPEC, json!({}));
        assert_eq!(emptied.map(|o| o["deleted"].clone()), Some(json!([id.0])));
        assert!(state.item(&id).is_none());
        assert!(state.is_tombstoned(&id));
    }
}
