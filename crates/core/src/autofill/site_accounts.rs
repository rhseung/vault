use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::passkey::Stored;
use super::site;
use crate::import::draft::host;
use crate::items::structured::text;
use crate::model::{ItemId, State};
use crate::registry::{Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub url: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Account {
    pub item: ItemId,
    pub title: String,
    pub user: String,
    pub passkey: bool,
    pub password: bool,
    pub code: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub host: String,
    pub accounts: Vec<Account>,
}

#[query(
    id = "autofill.site-accounts",
    summary = "List the accounts saved for a page, without values",
    access = "read"
)]
pub fn run(state: &State, input: Input, _env: &Env) -> Result<Output, OpError> {
    let mut accounts: Vec<Account> = site::logins(state, &input.url)
        .map(|item| {
            let passkey = Stored::of(item);
            let user = match text(item, "username") {
                "" => passkey.as_ref().map_or_default(|p| p.username.clone()),
                user => user.to_owned(),
            };
            Account {
                item: item.id.clone(),
                title: item.title.clone(),
                user,
                passkey: passkey.is_some(),
                password: !text(item, "password").is_empty(),
                code: !text(item, "otp").is_empty(),
                color: item.color.clone(),
            }
        })
        .collect();
    accounts.sort_by(|a, b| {
        let rank = |a: &Account| u8::from(a.passkey) + u8::from(a.password) + u8::from(a.code);
        rank(b).cmp(&rank(a)).then_with(|| a.user.cmp(&b.user))
    });
    Ok(Output {
        host: host(&input.url),
        accounts,
    })
}
