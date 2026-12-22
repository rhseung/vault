use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::passkey::Stored;
use super::site::website_matches;
use crate::import::draft::host;
use crate::items::structured::text;
use crate::model::{ItemId, State};
use crate::registry::{Env, OpError};
use crate::urls::UrlMatch;

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct Input {}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Password {
    pub item: ItemId,
    pub service: String,
    #[serde(rename = "match")]
    pub url_match: &'static str,
    pub site: String,
    pub user: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Passkey {
    pub item: ItemId,
    pub rp_id: String,
    pub user: String,
    pub credential_id: String,
    pub user_handle: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Code {
    pub item: ItemId,
    pub service: String,
    #[serde(rename = "match")]
    pub url_match: &'static str,
    pub site: String,
    pub label: String,
}

// 시스템 목록은 도메인이나 주소로만 맞추므로 정규식과 "제안 안 함"은 올리지 않는다.
fn service(saved: &str, mode: UrlMatch) -> Option<(String, &'static str)> {
    let with_scheme = |s: &str| {
        if s.contains("://") {
            s.to_owned()
        } else {
            format!("https://{s}")
        }
    };
    match mode {
        UrlMatch::Domain => Some((host(saved), "domain")).filter(|(h, _)| !h.is_empty()),
        // 같은 호스트는 www와 포트까지 구분하므로 스킴과 포트를 살린 origin을 넘긴다.
        UrlMatch::Host => url::Url::parse(&with_scheme(saved.trim()))
            .ok()
            .map(|u| u.origin())
            .filter(url::Origin::is_tuple)
            .map(|o| (o.ascii_serialization(), "host")),
        UrlMatch::Exact => Some((with_scheme(saved), "exact")),
        UrlMatch::Regex | UrlMatch::Never => None,
    }
}

// 시스템 자동완성 목록(ASCredentialIdentityStore)에 미리 올려 둘 것. 비밀번호와 키는 들어가지 않는다.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub passwords: Vec<Password>,
    pub passkeys: Vec<Passkey>,
    pub codes: Vec<Code>,
}

#[query(
    id = "autofill.provider-identities",
    summary = "List the user names, passkeys and code labels the system autofill shows",
    access = "read"
)]
pub fn run(state: &State, _input: Input, _env: &Env) -> Result<Output, OpError> {
    let mut out = Output {
        passwords: Vec::new(),
        passkeys: Vec::new(),
        codes: Vec::new(),
    };
    for item in state
        .items()
        .filter(|i| i.in_use() && !i.draft && i.item_type == "login")
    {
        let mut services: Vec<(String, &'static str, String)> = website_matches(item)
            .into_iter()
            .filter_map(|(saved, mode)| service(saved, mode).map(|(s, m)| (s, m, saved.trim().to_owned())))
            .collect();
        services.sort();
        services.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1);
        let user = text(item, "username");
        let label = if user.is_empty() {
            item.title.clone()
        } else {
            user.to_owned()
        };
        for (service, url_match, site) in services {
            if !text(item, "password").is_empty() {
                out.passwords.push(Password {
                    item: item.id.clone(),
                    service: service.clone(),
                    url_match,
                    site: site.clone(),
                    user: user.to_owned(),
                });
            }
            if !text(item, "otp").is_empty() {
                out.codes.push(Code {
                    item: item.id.clone(),
                    service,
                    url_match,
                    site,
                    label: label.clone(),
                });
            }
        }
        if let Some(stored) = Stored::of(item) {
            out.passkeys.push(Passkey {
                item: item.id.clone(),
                rp_id: stored.rp_id,
                user: stored.username,
                credential_id: stored.credential_id,
                user_handle: stored.user_handle,
            });
        }
    }
    Ok(out)
}
