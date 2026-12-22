use std::io::Read as _;
use std::str::FromStr as _;

use age::armor::ArmoredReader;
use age::secrecy::ExposeSecret as _;
use age::x25519;
use serde_json::{Value, json};
use vault_core::model::{Secret, State};
use vault_core::registry::{self, Caller, Env};
use vault_core::wire::{ErrorCode, Response};
use zeroize::Zeroizing;

use crate::{Daemon, error, locked};

const PREFIX: &str = "AGE-SECRET-KEY-1";
const TITLE: &str = "age identity";

// 내 age 개인키는 Vault 항목에만 있다. 디스크 파일로 꺼내지 않는다.
fn identities(state: &State) -> Vec<x25519::Identity> {
    state
        .items()
        .flat_map(|item| item.fields.values())
        .filter(|f| f.value.expose().starts_with(PREFIX))
        .filter_map(|f| x25519::Identity::from_str(f.value.expose()).ok())
        .collect()
}

pub fn open(identities: &[x25519::Identity], armored: &str) -> Option<Secret> {
    let decryptor = age::Decryptor::new_buffered(ArmoredReader::new(armored.as_bytes())).ok()?;
    let mut reader = decryptor
        .decrypt(identities.iter().map(|i| i as &dyn age::Identity))
        .ok()?;
    let mut plain = Zeroizing::new(Vec::new());
    reader.read_to_end(&mut plain).ok()?;
    let text = Zeroizing::new(String::from_utf8(plain.to_vec()).ok()?);
    Some(Secret::new(text.as_str()))
}

impl Daemon {
    pub(crate) fn open_sealed(&self, name: &str, armored: &str) -> Result<Secret, Response> {
        let keys = identities(&self.state);
        if keys.is_empty() {
            return Err(error(
                ErrorCode::NotFound,
                "no age identity in Vault; run `vault env recipients add me`",
            ));
        }
        open(&keys, armored).ok_or_else(|| {
            error(
                ErrorCode::Denied,
                &format!("`{name}` is not sealed to your age key; ask a teammate to run `vault env reseal`"),
            )
        })
    }

    // 사람만 부른다. 없으면 새로 만들어 금고에 넣고 공개키만 돌려준다.
    pub(crate) fn age_identity(&mut self, caller: &Caller, now_ms: u64, seed: [u8; 16]) -> Response {
        if matches!(caller, Caller::Agent { .. }) {
            return error(ErrorCode::Denied, "only people manage the age key");
        }
        if !self.is_unlocked() {
            return locked();
        }
        if let Some(identity) = identities(&self.state).first() {
            return Response::Ok(json!({ "recipient": identity.to_public().to_string(), "created": false }));
        }
        // 팀원 대부분은 SSH 키로 받는데 age는 양자 내성 수신자와 고전 수신자를 한 파일에 섞지 못한다. 그래서 X25519를 쓴다.
        #[allow(deprecated)]
        let identity = x25519::Identity::generate();
        let recipient = identity.to_public().to_string();
        let Some(spec) = registry::op("item.create") else {
            return error(ErrorCode::Internal, "item.create is missing");
        };
        let key = identity.to_string();
        let input = json!({
            "type": "api-token",
            "title": TITLE,
            "fields": { "service": "age", "token": key.expose_secret() },
        });
        let env = Env {
            now_ms,
            device: self.clock.device().to_owned(),
            hlc: self.clock.tick(now_ms),
            seed,
            entropy: crate::entropy(),
            caller: Caller::Human,
            approved: true,
        };
        match spec.run(&self.state, input, &env) {
            Ok(outcome) => {
                for effect in &outcome.effects {
                    self.track(effect);
                    self.state.apply(effect);
                }
                Response::Ok(
                    json!({ "recipient": recipient, "created": true, "item": outcome.output.get("id").cloned().unwrap_or(Value::Null) }),
                )
            }
            Err(e) => Response::from_error(&e),
        }
    }
}
