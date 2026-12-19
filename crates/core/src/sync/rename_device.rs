use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use crate::model::{Effect, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: String,
}

#[action(id = "device.rename", summary = "Rename a device", access = "write")]
pub fn run(state: &State, input: Input, _env: &Env) -> Result<Change<Output>, OpError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(OpError::Invalid("device name is empty".into()));
    }
    let mut device = state
        .device(&input.id)
        .cloned()
        .ok_or_else(|| OpError::Unresolved(format!("device {}", input.id)))?;
    name.clone_into(&mut device.name);
    Ok(Change {
        effects: vec![Effect::PutDevice(device)],
        output: Output { id: input.id },
    })
}
