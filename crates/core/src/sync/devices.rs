use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use crate::model::{DeviceKind, State};
use crate::registry::{Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub devices: Vec<Row>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub added_ms: u64,
    pub seen_ms: u64,
    pub current: bool,
}

#[query(
    id = "device.list",
    summary = "List the devices that share this vault",
    access = "read"
)]
pub fn run(state: &State, _input: Input, env: &Env) -> Result<Output, OpError> {
    let mut devices: Vec<Row> = state
        .devices()
        .map(|d| Row {
            id: d.id.clone(),
            name: d.name.clone(),
            kind: d.kind,
            added_ms: d.added_ms,
            seen_ms: d.seen_ms,
            current: d.id == env.device,
        })
        .collect();
    devices.sort_by(|a, b| b.seen_ms.cmp(&a.seen_ms).then_with(|| a.name.cmp(&b.name)));
    Ok(Output { devices })
}
