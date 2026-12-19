use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use crate::model::{Effect, ItemId, State};
use crate::registry::{Change, Env, OpError};

const DAY_MS: u64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    // 주면 그보다 오래 휴지통에 있던 것만 지운다. 맥 앱은 30을 넘겨 자동으로 비운다.
    pub older_than_days: Option<u64>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub deleted: Vec<ItemId>,
}

#[action(
    id = "item.empty-trash",
    summary = "Delete the items in the trash for good",
    access = "destroy"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let cutoff = input.older_than_days.map_or(u64::MAX, |days| {
        env.now_ms.saturating_sub(days.saturating_mul(DAY_MS))
    });
    let deleted: Vec<ItemId> = state
        .items()
        .filter(|item| {
            item.trashed_ms
                .is_some_and(|at| input.older_than_days.is_none() || at <= cutoff)
        })
        .map(|item| item.id.clone())
        .collect();
    Ok(Change {
        effects: deleted
            .iter()
            .map(|id| Effect::DeleteItem {
                id: id.clone(),
                deleted_ms: env.now_ms,
            })
            .collect(),
        output: Output { deleted },
    })
}
