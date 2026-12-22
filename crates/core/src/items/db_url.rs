use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::structured;
use crate::model::{ItemId, Secret, State};
use crate::registry::{Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
    // TablePlus에서 열 주소(이름과 환경 색 포함).
    #[serde(default)]
    pub tableplus: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub url: Secret,
}

#[query(
    id = "item.db-url",
    summary = "Build the connection URL of a database item",
    access = "reveal"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Output, OpError> {
    let item = state
        .item(&input.id)
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    super::reveal::require_approval(item, "password", "item.db-url", env)?;
    let db = structured::connection(item)?;
    if db.engine().is_none() {
        return Err(OpError::Invalid(format!("{} has no known engine", item.title)));
    }
    let url = if input.tableplus {
        db.tableplus_url(&item.title, structured::text(item, "environment"))
    } else {
        db.url(true)
    };
    Ok(Output { url })
}
