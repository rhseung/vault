use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::passkey::Stored;
use crate::import::draft::host;
use crate::items::structured::{text, websites};
use crate::model::{ItemId, State};
use crate::registry::{Env, OpError};

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct Input {}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Password {
    pub item: ItemId,
    pub service: String,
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
    pub label: String,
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
        .filter(|i| i.trashed_ms.is_none() && !i.draft && i.item_type == "login")
    {
        let mut services: Vec<String> = websites(item)
            .into_iter()
            .map(host)
            .filter(|h| !h.is_empty())
            .collect();
        services.sort();
        services.dedup();
        let user = text(item, "username");
        let label = if user.is_empty() {
            item.title.clone()
        } else {
            user.to_owned()
        };
        for service in services {
            if !text(item, "password").is_empty() {
                out.passwords.push(Password {
                    item: item.id.clone(),
                    service: service.clone(),
                    user: user.to_owned(),
                });
            }
            if !text(item, "otp").is_empty() {
                out.codes.push(Code {
                    item: item.id.clone(),
                    service,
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
