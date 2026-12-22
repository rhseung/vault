use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use vault_macros::action;

use super::passkey::{self, Stored};
use crate::crypto::{PasskeyKey, passkey_flags};
use crate::model::{Effect, ItemId, Secret, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    #[serde(default)]
    pub origin: String,
    pub rp_id: Option<String>,
    /// The challenge as base64url.
    #[serde(default)]
    pub challenge: String,
    /// Set by the system credential provider, which hashes clientDataJSON itself and has already checked the origin.
    pub client_data_hash: Option<String>,
    /// `allowCredentials` ids as base64url. Empty means any passkey for the site.
    #[serde(default)]
    pub allow: Vec<String>,
    /// The passkey the person picked from `choices`.
    pub credential: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Choice {
    pub credential: String,
    pub item: ItemId,
    pub title: String,
    pub username: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    /// More than one passkey fits: ask the person, then call again with `credential`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<Choice>,
    /// `PublicKeyCredential` in its JSON form.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credential: Option<Value>,
}

#[action(
    id = "autofill.passkey-get",
    summary = "Sign in to a site with a passkey after the person confirms",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let rp_id = passkey::rp_for(
        &input.origin,
        input.rp_id.as_deref(),
        input.client_data_hash.as_deref(),
    )?;
    if input.client_data_hash.is_none() {
        passkey::unb64(&input.challenge)?;
    }
    let candidates: Vec<(&crate::model::Item, Stored)> = passkey::passkeys(state, &rp_id)
        .filter(|(_, s)| input.allow.is_empty() || input.allow.contains(&s.credential_id))
        .filter(|(_, s)| input.credential.as_ref().is_none_or(|c| *c == s.credential_id))
        .collect();
    let (item, stored) = match candidates.as_slice() {
        [] => {
            return Err(OpError::Invalid(
                "NotAllowedError: no passkey for this site".into(),
            ));
        }
        [one] => one,
        many => {
            return Ok(Change {
                effects: Vec::new(),
                output: Output {
                    choices: many
                        .iter()
                        .map(|(item, s)| Choice {
                            credential: s.credential_id.clone(),
                            item: item.id.clone(),
                            title: item.title.clone(),
                            username: s.username.clone(),
                            color: item.color.clone(),
                        })
                        .collect(),
                    credential: None,
                },
            });
        }
    };
    passkey::verified("autofill.passkey-get", env)?;

    let der = zeroize::Zeroizing::new(passkey::unb64(&stored.key)?);
    let key = PasskeyKey::from_pkcs8_der(&der)
        .map_err(|_| OpError::Invalid("the stored passkey is damaged".into()))?;
    let client_data = passkey::client_data("webauthn.get", &input.challenge, &input.origin);
    let hash = match &input.client_data_hash {
        Some(given) => passkey::hash32(given)?,
        None => Sha256::digest(client_data.as_bytes()).into(),
    };
    let assertion = key.assert(&rp_id, &hash, passkey_flags::SYNCED, stored.sign_count);

    let mut effects = Vec::new();
    if assertion.sign_count != stored.sign_count {
        let mut updated = (*item).clone();
        let next = Stored {
            sign_count: assertion.sign_count,
            ..stored.clone()
        };
        if let Some(field) = updated.fields.get_mut(passkey::FIELD) {
            field.value = Secret::new(serde_json::to_string(&next).map_err(|_| OpError::Output)?);
        }
        updated.updated_ms = env.now_ms;
        effects.push(Effect::PutItem(Box::new(updated)));
    }
    let credential = json!({
        "id": stored.credential_id,
        "rawId": stored.credential_id,
        "type": "public-key",
        "authenticatorAttachment": "platform",
        "response": {
            "clientDataJSON": passkey::b64(client_data.as_bytes()),
            "authenticatorData": passkey::b64(&assertion.authenticator_data),
            "signature": passkey::b64(&assertion.signature),
            "userHandle": stored.user_handle,
        },
        "clientExtensionResults": {},
    });
    Ok(Change {
        effects,
        output: Output {
            choices: Vec::new(),
            credential: Some(passkey::without_client_data(
                credential,
                input.client_data_hash.is_some(),
            )),
        },
    })
}
