use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use crate::model::{Effect, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: String,
    // 빠진 기기도 이미 받은 금고 키는 갖고 있다. 막으려면 금고 키를 바꿔야 한다.
    pub rotate_keys: bool,
}

#[action(
    id = "device.remove",
    summary = "Remove a device from the device list",
    access = "destroy"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    if input.id == env.device {
        return Err(OpError::Invalid("this device cannot remove itself".into()));
    }
    if state.device(&input.id).is_none() {
        return Err(OpError::Unresolved(format!("device {}", input.id)));
    }
    Ok(Change {
        effects: vec![Effect::RemoveDevice { id: input.id.clone() }],
        output: Output {
            id: input.id,
            rotate_keys: true,
        },
    })
}
