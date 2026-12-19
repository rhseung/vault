use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::{layout, structured};
use crate::crypto::Totp;
use crate::model::{Effect, Item, ItemId, Secret, State};
use crate::registry::{self, Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    /// The login to add the code to; a new login is made when left out.
    pub id: Option<ItemId>,
    /// `otpauth://totp/...` from a QR code.
    pub uri: Secret,
    pub title: Option<String>,
    pub website: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: ItemId,
    pub created: bool,
    pub issuer: Option<String>,
    pub account: Option<String>,
}

#[action(
    id = "item.otp-set",
    summary = "Add a one-time code from a QR code or otpauth link to a login",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let totp = Totp::parse(input.uri.expose()).map_err(|e| OpError::Invalid(e.to_string()))?;
    let issuer = totp.issuer().map(str::to_owned);
    let account = totp.account().map(str::to_owned);
    let (mut item, created) = if let Some(id) = &input.id {
        (
            state
                .item(id)
                .cloned()
                .ok_or_else(|| OpError::NotFound(id.clone()))?,
            false,
        )
    } else {
        let spec = registry::item_type("login").ok_or_else(|| OpError::UnknownItemType("login".into()))?;
        let title = input
            .title
            .clone()
            .or_else(|| issuer.clone())
            .or_else(|| account.clone())
            .unwrap_or_else(|| "2FA".into());
        let mut item = Item::new(ItemId(env.fresh_id()), spec.id, title, env.now_ms);
        layout::materialize(&mut item, spec);
        if let Some(account) = &account {
            structured::set(&mut item, "username", Secret::new(account.clone()));
        }
        (item, true)
    };
    if item.item_type != "login" {
        return Err(OpError::Invalid(format!("{} is not a login", item.title)));
    }
    let mut changed = structured::set(&mut item, "otp", Secret::new(totp.to_uri().as_str()));
    if let Some(website) = input.website.filter(|w| !w.trim().is_empty())
        && structured::text(&item, "website").is_empty()
    {
        changed |= structured::set(&mut item, "website", Secret::new(website));
    }
    let effects = if changed || created {
        item.updated_ms = env.now_ms;
        vec![Effect::PutItem(Box::new(item.clone()))]
    } else {
        Vec::new()
    };
    Ok(Change {
        effects,
        output: Output {
            id: item.id,
            created,
            issuer,
            account,
        },
    })
}
