use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use crate::model::{ItemId, Secret, State};
use crate::registry::{Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
    pub field: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub entries: Vec<Entry>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Entry {
    pub value: Secret,
    /// When this value was written, in milliseconds.
    pub at_ms: u64,
    pub counter: u32,
    pub device: String,
}

// 새것부터. 지금 값과 같은 값, 같은 값이 여러 번 나온 것은 한 번만 보인다.
#[query(
    id = "item.history",
    summary = "Show the earlier values of a password or other concealed field",
    access = "reveal"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Output, OpError> {
    let item = state
        .item(&input.id)
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    super::reveal::require_approval(item, &input.field, "item.history", env)?;
    let current = item.fields.get(&input.field).map(|f| f.value.expose());
    let mut revisions: Vec<_> = item.history.iter().filter(|r| r.field == input.field).collect();
    revisions.sort_by(|a, b| b.at.cmp(&a.at));
    let mut seen = Vec::new();
    let entries = revisions
        .into_iter()
        .filter(|r| current != Some(r.value.expose()))
        .filter(|r| {
            let fresh = !seen.contains(&r.value.expose());
            seen.push(r.value.expose());
            fresh
        })
        .map(|r| Entry {
            value: r.value.clone(),
            at_ms: r.at.ms,
            counter: r.at.counter,
            device: r.at.device.clone(),
        })
        .collect();
    Ok(Output { entries })
}
