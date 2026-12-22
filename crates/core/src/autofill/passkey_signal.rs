use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::passkey::{self, Stored};
use crate::items::structured::text;
use crate::model::{Effect, Item, ItemId, Secret, State};
use crate::registry::{Change, Env, OpError};

// WebAuthn Signal API. 사이트가 OS를 거쳐 알려 주는 것만 받으므로 출처 확인은 OS 몫이다.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(tag = "signal", rename_all = "kebab-case")]
pub enum Signal {
    Unknown {
        credential_id: String,
    },
    Accepted {
        user_handle: String,
        credential_ids: Vec<String>,
    },
    Rename {
        user_handle: String,
        name: String,
        #[serde(default)]
        display_name: Option<String>,
    },
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub rp_id: String,
    #[serde(flatten)]
    pub signal: Signal,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub trashed: Vec<ItemId>,
    pub renamed: Vec<ItemId>,
}

#[action(
    id = "autofill.passkey-signal",
    summary = "Apply a site's report that a passkey was removed or its user renamed",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let mut out = Output {
        trashed: Vec::new(),
        renamed: Vec::new(),
    };
    let mut effects = Vec::new();
    let live = passkey::passkeys(state, &input.rp_id).filter(|(item, _)| item.trashed_ms.is_none());
    match &input.signal {
        Signal::Unknown { credential_id } => {
            for (item, _) in live.filter(|(_, s)| s.credential_id == *credential_id) {
                retire(item, env, &mut effects, &mut out);
            }
        }
        Signal::Accepted {
            user_handle,
            credential_ids,
        } => {
            for (item, _) in live
                .filter(|(_, s)| s.user_handle == *user_handle && !credential_ids.contains(&s.credential_id))
            {
                retire(item, env, &mut effects, &mut out);
            }
        }
        Signal::Rename {
            user_handle,
            name,
            display_name,
        } => {
            for (item, stored) in live.filter(|(_, s)| s.user_handle == *user_handle) {
                let next = Stored {
                    username: name.clone(),
                    user_display_name: display_name
                        .clone()
                        .unwrap_or_else(|| stored.user_display_name.clone()),
                    ..stored.clone()
                };
                if next == stored {
                    continue;
                }
                let mut updated = item.clone();
                if let Some(field) = updated.fields.get_mut(passkey::FIELD) {
                    field.value = Secret::new(serde_json::to_string(&next).map_err(|_| OpError::Output)?);
                }
                updated.updated_ms = env.now_ms;
                effects.push(Effect::PutItem(Box::new(updated)));
                out.renamed.push(item.id.clone());
            }
        }
    }
    Ok(Change { effects, output: out })
}

// 사이트가 버린 키만 든 항목은 휴지통으로 보내 30일 안에는 되살릴 수 있게 한다.
// 비밀번호도 든 항목은 비밀번호를 잃지 않도록 그대로 둔다.
fn retire(item: &Item, env: &Env, effects: &mut Vec<Effect>, out: &mut Output) {
    if !text(item, "password").is_empty() {
        return;
    }
    let mut updated = item.clone();
    updated.trashed_ms = Some(env.now_ms);
    updated.updated_ms = env.now_ms;
    effects.push(Effect::PutItem(Box::new(updated)));
    out.trashed.push(item.id.clone());
}
