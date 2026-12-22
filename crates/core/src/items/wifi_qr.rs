use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::structured::text;
use crate::model::{ItemId, Secret, State, WifiNetwork};
use crate::registry::{Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    /// `WIFI:` text to draw as a QR code that phones join by scanning.
    pub payload: Secret,
    pub ssid: String,
}

#[query(
    id = "item.wifi-qr",
    summary = "Make the join QR code for a Wi-Fi item",
    access = "reveal"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Output, OpError> {
    let item = state
        .item(&input.id)
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    super::reveal::require_approval(item, "password", "item.wifi-qr", env)?;
    if item.item_type != "wifi" {
        return Err(OpError::Invalid(format!("{} is not a Wi-Fi item", item.title)));
    }
    let network = WifiNetwork {
        ssid: text(item, "ssid").to_owned(),
        password: text(item, "password").to_owned(),
        security: text(item, "security").to_owned(),
        hidden: text(item, "hidden") == "true",
    };
    if network.ssid.is_empty() {
        return Err(OpError::Invalid(format!("{} has no SSID", item.title)));
    }
    Ok(Output {
        payload: Secret::new(network.to_qr()),
        ssid: network.ssid,
    })
}
