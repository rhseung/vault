use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use crate::model::{ItemId, Secret, State};
use crate::registry::{Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    // 항목 전체를 CBOR로 담은 base64. 다른 금고 엔진의 item.adopt에 그대로 넘긴다.
    pub item: Secret,
}

#[query(
    id = "item.export",
    summary = "Hand over a whole item, history included, to move it to another vault",
    access = "reveal"
)]
pub fn run(state: &State, input: Input, _env: &Env) -> Result<Output, OpError> {
    let item = state
        .item(&input.id)
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    let bytes = item.to_cbor().map_err(|_| OpError::Input)?;
    Ok(Output {
        item: Secret::new(STANDARD.encode(&*bytes)),
    })
}
