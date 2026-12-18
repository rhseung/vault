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
    id = "item.restore",
    summary = "Take an item back out of the trash",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let mut item = state
        .item(&input.id)
        .cloned()
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    let mut effects = Vec::new();
    if item.trashed_ms.take().is_some() {
        item.updated_ms = env.now_ms;
        effects.push(Effect::PutItem(Box::new(item)));
    }
    Ok(Change {
        effects,
        output: Output { id: input.id },
    })
}
