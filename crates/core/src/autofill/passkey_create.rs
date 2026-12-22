use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use vault_macros::action;

use super::passkey::{self, AAGUID, EntropyRng, Stored};
use crate::crypto::{ES256, PasskeyKey, generate_credential_id, passkey_flags};
use crate::model::{Effect, Field, Item, ItemId, State};
use crate::registry::{self, Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Rp {
    pub id: Option<String>,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct User {
    /// user.id as base64url.
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub display_name: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    /// The page origin the browser reports, e.g. `https://login.example.com`.
    #[serde(default)]
    pub origin: String,
    pub rp: Rp,
    pub user: User,
    /// The challenge as base64url.
    #[serde(default)]
    pub challenge: String,
    /// Set by the system credential provider, which hashes clientDataJSON itself and has already checked the origin.
    pub client_data_hash: Option<String>,
    /// `pubKeyCredParams` algorithms. Empty means any.
    #[serde(default)]
    pub algorithms: Vec<i64>,
    /// `excludeCredentials` ids as base64url.
    #[serde(default)]
    pub exclude: Vec<String>,
    /// Put the passkey on this login instead of a new one.
    pub item: Option<ItemId>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub item: ItemId,
    /// `PublicKeyCredential` in its JSON form.
    pub credential: Value,
}

#[action(
    id = "autofill.passkey-create",
    summary = "Make a passkey for a site after the person confirms",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let rp_id = passkey::rp_for(
        &input.origin,
        input.rp.id.as_deref(),
        input.client_data_hash.as_deref(),
    )?;
    if !input.algorithms.is_empty() && !input.algorithms.contains(&ES256) {
        return Err(OpError::Invalid(
            "NotSupportedError: Vault makes ES256 passkeys".into(),
        ));
    }
    if passkey::passkeys(state, &rp_id).any(|(_, s)| input.exclude.contains(&s.credential_id)) {
        return Err(OpError::Invalid(
            "InvalidStateError: this site already has the passkey".into(),
        ));
    }
    passkey::unb64(&input.user.id)?;
    match &input.client_data_hash {
        Some(given) => {
            passkey::hash32(given)?;
        }
        None => {
            passkey::unb64(&input.challenge)?;
        }
    }
    passkey::verified("autofill.passkey-create", env)?;

    let mut rng = EntropyRng::new(env)?;
    let key =
        PasskeyKey::generate(&mut rng).map_err(|_| OpError::Invalid("no randomness to make a key".into()))?;
    let credential_id = generate_credential_id(&mut rng)
        .map_err(|_| OpError::Invalid("no randomness to make a key".into()))?;
    let id = passkey::b64(&credential_id);
    let der = key.to_pkcs8_der().map_err(|_| OpError::Output)?;
    let stored = Stored {
        credential_id: id.clone(),
        rp_id: rp_id.clone(),
        username: input.user.name.clone(),
        user_display_name: input.user.display_name.clone(),
        user_handle: input.user.id.clone(),
        key: passkey::b64(&der),
        sign_count: 0,
    };
    let stored_json = serde_json::to_string(&stored).map_err(|_| OpError::Output)?;

    let mut item = if let Some(id) = &input.item {
        let item = state.item(id).ok_or_else(|| OpError::NotFound(id.clone()))?;
        if item.item_type != "login" {
            return Err(OpError::Invalid(format!("{} is not a login", item.title)));
        }
        item.clone()
    } else {
        let spec = registry::item_type("login").ok_or_else(|| OpError::UnknownItemType("login".into()))?;
        let title = if input.rp.name.is_empty() {
            rp_id.clone()
        } else {
            input.rp.name.clone()
        };
        let mut item = Item::new(ItemId(env.fresh_id()), spec.id, title, env.now_ms);
        item.fields
            .insert("username".into(), Field::new(input.user.name.clone()));
        item.fields
            .insert("website".into(), Field::new(format!("https://{rp_id}")));
        crate::items::layout::materialize(&mut item, spec);
        item
    };
    item.fields
        .entry(passkey::FIELD.into())
        .or_insert_with(|| Field::new(""))
        .value = crate::model::Secret::new(stored_json);
    item.updated_ms = env.now_ms;

    let client_data = passkey::client_data("webauthn.create", &input.challenge, &input.origin);
    let flags = passkey_flags::SYNCED;
    let auth_data = key.attested_data(&rp_id, &credential_id, &AAGUID, flags);
    let attestation = key.attestation_object(&rp_id, &credential_id, &AAGUID, flags);
    let credential = json!({
        "id": id,
        "rawId": id,
        "type": "public-key",
        "authenticatorAttachment": "platform",
        "response": {
            "clientDataJSON": passkey::b64(client_data.as_bytes()),
            "attestationObject": passkey::b64(&attestation),
            "authenticatorData": passkey::b64(&auth_data),
            "publicKey": passkey::b64(&key.public_key_der()),
            "publicKeyAlgorithm": ES256,
            "transports": ["hybrid", "internal"],
        },
        "clientExtensionResults": { "credProps": { "rk": true } },
    });
    let item_id = item.id.clone();
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(item))],
        output: Output {
            item: item_id,
            credential: passkey::without_client_data(credential, input.client_data_hash.is_some()),
        },
    })
}
