use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ssh_key::private::{Ed25519Keypair, KeypairData};
use ssh_key::{LineEnding, PrivateKey};
use vault_macros::action;

use super::ssh_import;
use crate::model::{ItemId, Secret, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    /// Item title. Defaults to the comment, then the key type.
    pub title: Option<String>,
    /// The key comment, usually an email or `user@host`.
    #[serde(default)]
    pub comment: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: ItemId,
    pub public_key: String,
    pub fingerprint: String,
}

// Ed25519만 만든다. RSA는 키 생성이 느리고 GitHub 등 주요 서비스가 모두 Ed25519를 받는다.
#[action(
    id = "item.ssh-generate",
    summary = "Make a new Ed25519 SSH key and save it as an SSH key item",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let seed = env
        .entropy
        .bytes()
        .ok_or_else(|| OpError::Invalid("no randomness to make a key".into()))?;
    let keypair = KeypairData::Ed25519(Ed25519Keypair::from_seed(seed));
    let key = PrivateKey::new(keypair, input.comment)
        .map_err(|_| OpError::Invalid("could not make the key".into()))?;
    let text = key
        .to_openssh(LineEnding::LF)
        .map_err(|_| OpError::Invalid("could not encode the key".into()))?;
    let public_key = key
        .public_key()
        .to_openssh()
        .map_err(|_| OpError::Invalid("could not encode the key".into()))?;
    let change = ssh_import::run(
        state,
        ssh_import::Input {
            private_key: Secret::new(text.to_string()),
            title: input.title,
        },
        env,
    )?;
    Ok(Change {
        effects: change.effects,
        output: Output {
            id: change.output.id,
            public_key,
            fingerprint: change.output.fingerprint,
        },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::SPEC;
    use crate::model::State;
    use crate::registry::{Caller, Entropy, Env};

    #[test]
    fn makes_a_key_the_agent_can_use() -> Result<(), Box<dyn std::error::Error>> {
        let mut state = State::default();
        let env = Env {
            entropy: Entropy::new([7; 32]),
            seed: [7; 16],
            ..Env::fixed(Caller::Human)
        };
        let made = SPEC.run(&state, json!({ "comment": "me@test" }), &env)?;
        for effect in &made.effects {
            state.apply(effect);
        }
        let public = made.output["public_key"].as_str().unwrap_or_default();
        assert!(public.starts_with("ssh-ed25519 ") && public.ends_with(" me@test"));
        let keys = crate::ssh::key::list(&state);
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].title, "me@test");
        assert!(SPEC.run(&state, json!({}), &Env::fixed(Caller::Human)).is_err());
        Ok(())
    }
}
