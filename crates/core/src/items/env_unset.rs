use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::structured;
use crate::model::{Effect, ItemId, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
    pub key: String,
    // 주면 그 프로필 값만 지운다. 비우면 행 전체를 지운다.
    pub profile: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: ItemId,
    pub removed: bool,
}

#[action(
    id = "item.env-unset",
    summary = "Remove a variable, or one profile's value, from an environment variable bundle",
    access = "destroy"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let mut item = state
        .item(&input.id)
        .cloned()
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    let mut table = structured::env_table(&item)?;
    let before = table.clone();
    match &input.profile {
        Some(profile) => {
            if let Some(row) = table.rows.iter_mut().find(|r| r.key == input.key) {
                row.values.remove(profile);
            }
        }
        None => table.rows.retain(|r| r.key != input.key),
    }
    let removed = table != before;
    let mut effects = Vec::new();
    if removed {
        structured::set(&mut item, "variables", table.to_value());
        item.updated_ms = env.now_ms;
        effects.push(Effect::PutItem(Box::new(item)));
    }
    Ok(Change {
        effects,
        output: Output {
            id: input.id,
            removed,
        },
    })
}
