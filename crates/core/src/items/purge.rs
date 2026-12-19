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
}

#[action(
    id = "item.purge",
    summary = "Delete an item for good on every device",
    access = "destroy"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    if state.item(&input.id).is_none() {
        return Err(OpError::NotFound(input.id));
    }
    Ok(Change {
        effects: vec![Effect::DeleteItem {
            id: input.id.clone(),
            deleted_ms: env.now_ms,
        }],
        output: Output { id: input.id },
    })
}
