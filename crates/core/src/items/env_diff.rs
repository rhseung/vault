use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::structured;
use crate::model::{Difference, ItemId, State};
use crate::registry::{Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
    pub left: String,
    pub right: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub profiles: Vec<String>,
    pub differences: Vec<Line>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Line {
    pub key: String,
    #[schemars(with = "String")]
    pub difference: Difference,
}

#[query(
    id = "item.env-diff",
    summary = "Compare two profiles of an environment variable bundle by name, without values",
    access = "read"
)]
pub fn run(state: &State, input: Input, _env: &Env) -> Result<Output, OpError> {
    let item = state
        .item(&input.id)
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    let table = structured::env_table(item)?;
    Ok(Output {
        profiles: table.profiles(),
        differences: table
            .diff(&input.left, &input.right)
            .into_iter()
            .map(|(key, difference)| Line { key, difference })
            .collect(),
    })
}
