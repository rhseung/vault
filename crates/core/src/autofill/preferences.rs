use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::rule;
use crate::model::State;
use crate::registry::{Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub autosubmit: bool,
}

#[query(
    id = "autofill.preferences",
    summary = "Read the autofill settings shared by every device",
    access = "read"
)]
pub fn run(state: &State, _input: Input, _env: &Env) -> Result<Output, OpError> {
    Ok(Output {
        autosubmit: rule::autosubmit(state),
    })
}
