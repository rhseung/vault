use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use crate::model::{Device, DeviceKind, Effect, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub name: String,
    pub kind: DeviceKind,
    /// Ed25519 public key, base64.
    #[serde(default)]
    pub signing_key: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: String,
    pub added: bool,
}

// 이 기기(`env.device`)를 목록에 올리거나, 이미 있으면 이름과 마지막 사용 시각만 고친다.
#[action(
    id = "device.register",
    summary = "Add this device to the device list",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(OpError::Invalid("device name is empty".into()));
    }
    let signing_key = match input.signing_key {
        Some(key) => STANDARD
            .decode(key)
            .map_err(|_| OpError::Invalid("signing_key is not base64".into()))?,
        None => Vec::new(),
    };
    let existing = state.device(&env.device);
    let device = Device {
        id: env.device.clone(),
        name: name.to_owned(),
        kind: input.kind,
        signing_key: if signing_key.is_empty() {
            existing.map_or_default(|d| d.signing_key.clone())
        } else {
            signing_key
        },
        added_ms: existing.map_or(env.now_ms, |d| d.added_ms),
        seen_ms: env.now_ms,
    };
    Ok(Change {
        effects: vec![Effect::PutDevice(device)],
        output: Output {
            id: env.device.clone(),
            added: existing.is_none(),
        },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::model::State;
    use crate::registry::{Caller, Env};

    fn apply(
        state: &mut State,
        spec: &crate::registry::OpSpec,
        input: serde_json::Value,
        env: &Env,
    ) -> serde_json::Value {
        match spec.run(state, input, env) {
            Ok(outcome) => {
                for effect in &outcome.effects {
                    state.apply(effect);
                }
                outcome.output
            }
            Err(e) => json!({ "error": e.to_string() }),
        }
    }

    #[test]
    fn registers_renames_and_removes_devices() {
        let mut state = State::default();
        let mut mac = Env::fixed(Caller::Human);
        mac.device = "mac".into();
        mac.now_ms = 5;
        let mut phone = Env::fixed(Caller::Human);
        phone.device = "phone".into();
        phone.now_ms = 9;

        let added = apply(
            &mut state,
            &super::SPEC,
            json!({ "name": "MacBook Pro", "kind": "mac" }),
            &mac,
        );
        assert_eq!(added["added"], json!(true));
        apply(
            &mut state,
            &super::SPEC,
            json!({ "name": "iPhone", "kind": "iphone", "signing_key": "AQID" }),
            &phone,
        );
        mac.now_ms = 20;
        let again = apply(
            &mut state,
            &super::SPEC,
            json!({ "name": "MacBook Pro", "kind": "mac" }),
            &mac,
        );
        assert_eq!(again["added"], json!(false));
        assert_eq!(
            state.device("mac").map(|d| (d.added_ms, d.seen_ms)),
            Some((5, 20))
        );
        assert_eq!(
            state.device("phone").map(|d| d.signing_key.clone()),
            Some(vec![1, 2, 3])
        );

        let listed = apply(&mut state, &crate::sync::devices::SPEC, json!({}), &mac);
        assert_eq!(listed["devices"][0]["id"], json!("mac"));
        assert_eq!(listed["devices"][0]["current"], json!(true));

        apply(
            &mut state,
            &crate::sync::rename_device::SPEC,
            json!({ "id": "phone", "name": "Old iPhone" }),
            &mac,
        );
        assert_eq!(state.device("phone").map(|d| d.name.as_str()), Some("Old iPhone"));

        let refused = apply(
            &mut state,
            &crate::sync::remove_device::SPEC,
            json!({ "id": "mac" }),
            &mac,
        );
        assert!(refused["error"].is_string());
        apply(
            &mut state,
            &crate::sync::remove_device::SPEC,
            json!({ "id": "phone" }),
            &mac,
        );
        assert!(state.device("phone").is_none());
    }
}
