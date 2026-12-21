use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::universal_memory::{self as memory, AppMemory};
use crate::model::State;
use crate::registry::{Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub apps: Vec<AppMemory>,
}

#[query(
    id = "autofill.universal-apps",
    summary = "List apps with remembered items and fill methods",
    access = "read"
)]
pub fn run(state: &State, _input: Input, _env: &Env) -> Result<Output, OpError> {
    Ok(Output {
        apps: memory::all(state),
    })
}
