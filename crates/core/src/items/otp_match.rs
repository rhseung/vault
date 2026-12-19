use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::structured::text;
use crate::crypto::Totp;
use crate::import::draft::host;
use crate::model::{ItemId, Secret, State};
use crate::registry::{Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub uri: Secret,
    /// The page the QR code was on, such as the browser's current tab.
    pub website: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub issuer: Option<String>,
    pub account: Option<String>,
    pub candidates: Vec<Candidate>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Candidate {
    pub id: ItemId,
    pub title: String,
    pub username: String,
    pub has_otp: bool,
}

// QR을 찍은 페이지의 도메인, QR의 발급자와 계정으로 붙일 로그인을 고른다. 값은 돌려주지 않는다.
#[query(
    id = "item.otp-match",
    summary = "Suggest which login a scanned 2FA QR code belongs to",
    access = "read"
)]
pub fn run(state: &State, input: Input, _env: &Env) -> Result<Output, OpError> {
    let totp = Totp::parse(input.uri.expose()).map_err(|e| OpError::Invalid(e.to_string()))?;
    let issuer = totp.issuer().map(str::to_lowercase);
    let account = totp.account().map(str::to_lowercase);
    let page = input.website.as_deref().map(host).filter(|h| !h.is_empty());
    let mut scored: Vec<(u32, Candidate)> = state
        .items()
        .filter(|item| item.item_type == "login" && item.trashed_ms.is_none())
        .filter_map(|item| {
            let item_host = host(text(item, "website"));
            let title = item.title.to_lowercase();
            let username = text(item, "username");
            let mut score = 0;
            if let Some(page) = &page
                && !item_host.is_empty()
                && (page == &item_host
                    || page.ends_with(&format!(".{item_host}"))
                    || item_host.ends_with(&format!(".{page}")))
            {
                score += 4;
            }
            if let Some(issuer) = &issuer
                && (title.contains(issuer.as_str()) || item_host.contains(issuer.as_str()))
            {
                score += 2;
            }
            if account.as_deref().is_some_and(|a| a == username.to_lowercase()) {
                score += 2;
            }
            (score > 0).then(|| {
                (
                    score,
                    Candidate {
                        id: item.id.clone(),
                        title: item.title.clone(),
                        username: username.to_owned(),
                        has_otp: !text(item, "otp").is_empty(),
                    },
                )
            })
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.title.cmp(&b.1.title)));
    Ok(Output {
        issuer: totp.issuer().map(str::to_owned),
        account: totp.account().map(str::to_owned),
        candidates: scored.into_iter().take(5).map(|(_, c)| c).collect(),
    })
}
