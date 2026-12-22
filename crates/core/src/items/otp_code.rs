use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::structured::text;
use crate::crypto::Totp;
use crate::model::{ItemId, Secret, State};
use crate::registry::{Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub code: Secret,
    pub remaining_seconds: u64,
    pub period: u64,
}

#[query(
    id = "item.otp-code",
    summary = "Show a login's current one-time code",
    access = "reveal"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Output, OpError> {
    let item = state
        .item(&input.id)
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    super::reveal::require_approval(item, "otp", "item.otp-code", env)?;
    let uri = text(item, "otp");
    if uri.is_empty() {
        return Err(OpError::Invalid(format!("{} has no one-time code", item.title)));
    }
    let totp = Totp::parse(uri).map_err(|e| OpError::Invalid(e.to_string()))?;
    let window = totp.window(env.now_ms / 1000);
    Ok(Output {
        code: Secret::new(window.current.expose()),
        remaining_seconds: window.remaining,
        period: window.period,
    })
}
