use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand_core::{TryCryptoRng, TryRng};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::model::{Item, ItemId, State};
use crate::registry::{ApprovalRequest, Env, OpError};

pub const FIELD: &str = "passkey";
// Vault가 만든 패스키의 AAGUID. RP가 제공자 이름과 아이콘을 보여 줄 때 쓴다.
pub const AAGUID: [u8; 16] = [
    0x6b, 0x1f, 0x0a, 0x52, 0x7a, 0x3e, 0x4c, 0x55, 0x9f, 0x0e, 0x2d, 0x7c, 0x3b, 0x8e, 0x91, 0xa4,
];

// CXF passkey 모양 그대로 필드 값에 JSON으로 둔다. signCount는 가져온 패스키가 0이 아닌 카운터를 가질 때만 쓴다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stored {
    pub credential_id: String,
    pub rp_id: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub user_display_name: String,
    #[serde(default)]
    pub user_handle: String,
    pub key: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub sign_count: u32,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl Stored {
    pub fn of(item: &Item) -> Option<Self> {
        let value = item.fields.get(FIELD)?.value.expose();
        serde_json::from_str(value).ok()
    }
}

pub fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn unb64(text: &str) -> Result<Vec<u8>, OpError> {
    URL_SAFE_NO_PAD
        .decode(text.trim_end_matches('='))
        .map_err(|_| OpError::Invalid("expected base64url".into()))
}

// WebAuthn의 RP ID 규칙: https 출처(로컬은 http://localhost)이고, RP ID는 출처 호스트와 같거나 그 상위 도메인이다.
pub fn relying_party(origin: &str, rp_id: Option<&str>) -> Result<String, OpError> {
    let security = || OpError::Invalid("SecurityError: the origin cannot use this relying party".into());
    let (scheme, rest) = origin.split_once("://").ok_or_else(security)?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority
        .rsplit_once(':')
        .filter(|(_, port)| port.chars().all(|c| c.is_ascii_digit()))
        .map_or(authority, |(host, _)| host)
        .to_ascii_lowercase();
    let local = host == "localhost";
    if !(scheme == "https" || (scheme == "http" && local)) || host.is_empty() {
        return Err(security());
    }
    let rp = rp_id.map_or_else(|| host.clone(), str::to_ascii_lowercase);
    let inside = host == rp || host.ends_with(&format!(".{rp}"));
    if !inside || (!rp.contains('.') && rp != "localhost") {
        return Err(security());
    }
    Ok(rp)
}

// 시스템 제공자 경로는 출처 대신 RP ID만 받는다. 출처 확인은 OS가 이미 했다.
pub fn rp_for(origin: &str, rp_id: Option<&str>, client_data_hash: Option<&str>) -> Result<String, OpError> {
    match (client_data_hash, rp_id) {
        (Some(_), Some(rp)) if rp.contains('.') || rp == "localhost" => Ok(rp.to_ascii_lowercase()),
        (Some(_), _) => Err(OpError::Invalid(
            "SecurityError: a relying party is needed".into(),
        )),
        (None, _) => relying_party(origin, rp_id),
    }
}

pub fn hash32(text: &str) -> Result<[u8; 32], OpError> {
    unb64(text)?
        .try_into()
        .map_err(|_| OpError::Invalid("clientDataHash must be 32 bytes".into()))
}

pub fn without_client_data(mut credential: serde_json::Value, drop: bool) -> serde_json::Value {
    if drop
        && let Some(response) = credential
            .get_mut("response")
            .and_then(serde_json::Value::as_object_mut)
    {
        response.remove("clientDataJSON");
    }
    credential
}

pub fn client_data(kind: &str, challenge: &str, origin: &str) -> String {
    serde_json::json!({ "type": kind, "challenge": challenge, "origin": origin, "crossOrigin": false })
        .to_string()
}

pub fn passkeys<'a>(state: &'a State, rp_id: &'a str) -> impl Iterator<Item = (&'a Item, Stored)> + 'a {
    state
        .items()
        .filter_map(|item| Some((item, Stored::of(item)?)))
        .filter(move |(_, stored)| stored.rp_id.eq_ignore_ascii_case(rp_id))
}

// 사람이 Touch ID로 확인하기 전에는 서명하지 않는다. 데몬이 승인 창을 띄운다.
pub fn verified(op: &str, env: &Env) -> Result<(), OpError> {
    if env.approved {
        Ok(())
    } else {
        Err(OpError::NeedsApproval(ApprovalRequest {
            op: op.to_owned(),
            caller: env.caller.clone(),
        }))
    }
}

pub fn find(state: &State, rp_id: &str, credential_id: &str) -> Option<(ItemId, Stored)> {
    passkeys(state, rp_id)
        .find(|(_, s)| s.credential_id == credential_id)
        .map(|(item, s)| (item.id.clone(), s))
}

// Env.entropy를 펼치는 결정적 난수. 키 하나와 credential ID 하나에 쓴다.
pub struct EntropyRng {
    seed: Zeroizing<[u8; 32]>,
    counter: u64,
}

impl std::fmt::Debug for EntropyRng {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EntropyRng(***)")
    }
}

impl EntropyRng {
    pub fn new(env: &Env) -> Result<Self, OpError> {
        let seed = env
            .entropy
            .bytes()
            .ok_or_else(|| OpError::Invalid("no randomness to make a key".into()))?;
        Ok(Self {
            seed: Zeroizing::new(*seed),
            counter: 0,
        })
    }
}

impl TryRng for EntropyRng {
    type Error = core::convert::Infallible;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        let mut b = [0u8; 4];
        self.try_fill_bytes(&mut b)?;
        Ok(u32::from_le_bytes(b))
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        let mut b = [0u8; 8];
        self.try_fill_bytes(&mut b)?;
        Ok(u64::from_le_bytes(b))
    }

    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Self::Error> {
        for chunk in dst.chunks_mut(32) {
            let block = Zeroizing::new(
                Sha256::new()
                    .chain_update(*self.seed)
                    .chain_update(self.counter.to_le_bytes())
                    .finalize(),
            );
            self.counter += 1;
            chunk.copy_from_slice(&block[..chunk.len()]);
        }
        Ok(())
    }
}

impl TryCryptoRng for EntropyRng {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_the_relying_party() {
        assert_eq!(
            relying_party("https://login.example.com", Some("example.com")).ok(),
            Some("example.com".into())
        );
        assert_eq!(
            relying_party("https://example.com:8443/x", None).ok(),
            Some("example.com".into())
        );
        assert_eq!(
            relying_party("http://localhost:3000", None).ok(),
            Some("localhost".into())
        );
        assert!(relying_party("http://example.com", None).is_err());
        assert!(relying_party("https://evil.com", Some("example.com")).is_err());
        assert!(relying_party("https://notexample.com", Some("example.com")).is_err());
        assert!(relying_party("https://example.com", Some("com")).is_err());
    }

    use p256::ecdsa::signature::Verifier as _;
    use p256::ecdsa::{Signature, VerifyingKey};
    use p256::pkcs8::DecodePublicKey as _;
    use serde_json::json;

    use crate::model::Effect;
    use crate::registry::{Caller, Entropy};

    type R = Result<(), Box<dyn std::error::Error>>;

    fn env(approved: bool, n: u8) -> Env {
        Env {
            approved,
            entropy: Entropy::new([n; 32]),
            seed: [n; 16],
            ..Env::fixed(Caller::Human)
        }
    }

    fn create(state: &mut State, user: &str, n: u8) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
        let input = json!({
            "origin": "https://login.example.com",
            "rp": { "id": "example.com", "name": "Example" },
            "user": { "id": b64(user.as_bytes()), "name": user, "display_name": user },
            "challenge": b64(b"register"),
            "algorithms": [-8, -7],
        });
        let asked = super::super::passkey_create::SPEC.run(state, input.clone(), &env(false, n));
        assert!(matches!(asked, Err(OpError::NeedsApproval(_))));
        let outcome = super::super::passkey_create::SPEC
            .run(state, input, &env(true, n))
            .map_err(|e| e.to_string())?;
        for effect in &outcome.effects {
            state.apply(effect);
        }
        Ok(outcome.output)
    }

    #[test]
    fn registers_and_signs_in() -> R {
        let mut state = State::default();
        let made = create(&mut state, "octo", 1)?;
        let credential = &made["credential"];
        let id = credential["id"].as_str().ok_or("id")?.to_owned();
        let client: serde_json::Value = serde_json::from_slice(&unb64(
            credential["response"]["clientDataJSON"].as_str().ok_or("cd")?,
        )?)?;
        assert_eq!(client["type"], "webauthn.create");
        assert_eq!(client["origin"], "https://login.example.com");
        let auth = unb64(credential["response"]["authenticatorData"].as_str().ok_or("ad")?)?;
        assert_eq!(&auth[..32], Sha256::digest(b"example.com").as_slice());
        assert_eq!(auth[32] & 0x45, 0x45);
        let public = VerifyingKey::from_public_key_der(&unb64(
            credential["response"]["publicKey"].as_str().ok_or("pk")?,
        )?)?;
        let item = state.items().next().ok_or("item")?;
        assert_eq!(item.item_type, "login");
        assert!(!serde_json::to_string(&made)?.contains(&Stored::of(item).ok_or("stored")?.key));

        let input = json!({ "origin": "https://example.com", "challenge": b64(b"login"), "allow": [id] });
        let outcome = super::super::passkey_get::SPEC
            .run(&state, input, &env(true, 2))
            .map_err(|e| e.to_string())?;
        let response = &outcome.output["credential"]["response"];
        let auth = unb64(response["authenticatorData"].as_str().ok_or("ad")?)?;
        let client = unb64(response["clientDataJSON"].as_str().ok_or("cd")?)?;
        let mut message = auth.clone();
        message.extend_from_slice(&Sha256::digest(&client));
        let signature = Signature::from_der(&unb64(response["signature"].as_str().ok_or("sig")?)?)?;
        public.verify(&message, &signature)?;
        assert_eq!(response["userHandle"], b64(b"octo"));
        assert_eq!(outcome.effects.len(), 0);
        Ok(())
    }

    #[test]
    fn the_system_provider_signs_the_hash_it_was_given() -> R {
        let mut state = State::default();
        let hash = Sha256::digest(b"client data the system built");
        let input = json!({
            "rp": { "id": "example.com" },
            "user": { "id": b64(b"octo"), "name": "octo" },
            "client_data_hash": b64(&hash),
        });
        let made = super::super::passkey_create::SPEC
            .run(&state, input, &env(true, 9))
            .map_err(|e| e.to_string())?;
        for effect in &made.effects {
            state.apply(effect);
        }
        let credential = &made.output["credential"];
        assert!(credential["response"].get("clientDataJSON").is_none());
        let public = VerifyingKey::from_public_key_der(&unb64(
            credential["response"]["publicKey"].as_str().ok_or("pk")?,
        )?)?;
        let id = credential["id"].clone();
        let input = json!({ "rp_id": "example.com", "client_data_hash": b64(&hash), "credential": id });
        let outcome = super::super::passkey_get::SPEC
            .run(&state, input, &env(true, 10))
            .map_err(|e| e.to_string())?;
        let response = &outcome.output["credential"]["response"];
        let mut message = unb64(response["authenticatorData"].as_str().ok_or("ad")?)?;
        message.extend_from_slice(&hash);
        let signature = Signature::from_der(&unb64(response["signature"].as_str().ok_or("sig")?)?)?;
        public.verify(&message, &signature)?;

        let no_rp = json!({ "client_data_hash": b64(&hash), "credential": id });
        assert!(
            super::super::passkey_get::SPEC
                .run(&state, no_rp, &env(true, 11))
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn asks_which_passkey_and_refuses_other_sites() -> R {
        let mut state = State::default();
        create(&mut state, "a", 3)?;
        create(&mut state, "b", 4)?;
        let input = json!({ "origin": "https://example.com", "challenge": b64(b"x") });
        let outcome = super::super::passkey_get::SPEC
            .run(&state, input, &env(false, 5))
            .map_err(|e| e.to_string())?;
        let choices = outcome.output["choices"].as_array().ok_or("choices")?;
        assert_eq!(choices.len(), 2);
        let picked = choices[1]["credential"].clone();
        let input = json!({ "origin": "https://example.com", "challenge": b64(b"x"), "credential": picked });
        let asked = super::super::passkey_get::SPEC.run(&state, input, &env(false, 5));
        assert!(matches!(asked, Err(OpError::NeedsApproval(_))));

        let other = json!({ "origin": "https://other.com", "challenge": b64(b"x") });
        assert!(
            super::super::passkey_get::SPEC
                .run(&state, other, &env(true, 6))
                .is_err()
        );

        let exclude = json!({
            "origin": "https://example.com", "rp": { "name": "E" }, "user": { "id": b64(b"a") },
            "challenge": b64(b"r"), "exclude": [choices[0]["credential"]],
        });
        assert!(
            super::super::passkey_create::SPEC
                .run(&state, exclude, &env(true, 7))
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn imported_counters_go_up() -> R {
        let mut state = State::default();
        create(&mut state, "a", 8)?;
        let mut item = state.items().next().ok_or("item")?.clone();
        let mut stored = Stored::of(&item).ok_or("stored")?;
        stored.sign_count = 41;
        item.fields.get_mut(FIELD).ok_or("field")?.value =
            crate::model::Secret::new(serde_json::to_string(&stored)?);
        state.apply(&Effect::PutItem(Box::new(item)));
        let input = json!({ "origin": "https://example.com", "challenge": b64(b"x") });
        let outcome = super::super::passkey_get::SPEC
            .run(&state, input, &env(true, 9))
            .map_err(|e| e.to_string())?;
        let [Effect::PutItem(updated)] = outcome.effects.as_slice() else {
            return Err("expected the counter to be saved".into());
        };
        assert_eq!(Stored::of(updated).ok_or("stored")?.sign_count, 42);
        Ok(())
    }

    #[test]
    fn refuses_without_randomness() {
        let input = json!({
            "origin": "https://example.com", "rp": {}, "user": { "id": "YQ" }, "challenge": "Yw",
        });
        let env = Env {
            approved: true,
            ..Env::fixed(Caller::Human)
        };
        assert!(
            super::super::passkey_create::SPEC
                .run(&State::default(), input, &env)
                .is_err()
        );
    }

    #[test]
    fn follows_what_the_site_reports() -> R {
        let mut state = State::default();
        let a = create(&mut state, "a", 21)?;
        create(&mut state, "b", 22)?;
        let a_id = a["credential"]["id"].as_str().ok_or("id")?.to_owned();

        let renamed = super::super::passkey_signal::SPEC
            .run(
                &state,
                json!({ "rp_id": "example.com", "signal": "rename", "user_handle": b64(b"b"), "name": "bee" }),
                &env(false, 23),
            )
            .map_err(|e| e.to_string())?;
        for effect in &renamed.effects {
            state.apply(effect);
        }
        assert_eq!(renamed.output["renamed"].as_array().map(Vec::len), Some(1));
        assert!(passkeys(&state, "example.com").any(|(_, s)| s.username == "bee"));

        let gone = super::super::passkey_signal::SPEC
            .run(
                &state,
                json!({ "rp_id": "example.com", "signal": "unknown", "credential_id": a_id }),
                &env(false, 24),
            )
            .map_err(|e| e.to_string())?;
        for effect in &gone.effects {
            state.apply(effect);
        }
        assert_eq!(gone.output["trashed"].as_array().map(Vec::len), Some(1));
        let live: Vec<String> = passkeys(&state, "example.com")
            .filter(|(item, _)| item.trashed_ms.is_none())
            .map(|(_, s)| s.username)
            .collect();
        assert_eq!(live, ["bee"]);
        Ok(())
    }
}
