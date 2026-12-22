use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::{layout, structured};
use crate::model::{Effect, Item, ItemId, Secret, State};
use crate::registry::{self, Change, Env, OpError};
use crate::ssh::key::{self, KeyError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    /// The OpenSSH private key file's text. Encrypted keys are refused.
    pub private_key: Secret,
    /// Defaults to the key's comment, then its type.
    pub title: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: ItemId,
    pub fingerprint: String,
    /// True when an item already held this key; nothing was written.
    pub existing: bool,
}

// 같은 키가 이미 있으면 새로 만들지 않는다. 홈 폴더 검사 뒤 같은 키를 두 번 옮겨도 항목이 하나다.
#[action(
    id = "item.ssh-import",
    summary = "Save an SSH private key as an SSH key item",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let described = key::describe(input.private_key.expose()).map_err(|e| match e {
        KeyError::Encrypted => {
            OpError::Invalid("the key has a passphrase; remove it with `ssh-keygen -p` first".into())
        }
        _ => OpError::Invalid("not an OpenSSH private key".into()),
    })?;
    if let Some(item) = state.items().find(|i| {
        i.item_type == key::ITEM_TYPE
            && i.trashed_ms.is_none()
            && structured::text(i, "fingerprint") == described.fingerprint
    }) {
        return Ok(Change {
            effects: Vec::new(),
            output: Output {
                id: item.id.clone(),
                fingerprint: described.fingerprint,
                existing: true,
            },
        });
    }
    let spec =
        registry::item_type(key::ITEM_TYPE).ok_or_else(|| OpError::UnknownItemType(key::ITEM_TYPE.into()))?;
    let title = input
        .title
        .filter(|t| !t.trim().is_empty())
        .or_else(|| Some(described.comment.clone()).filter(|c| !c.is_empty()))
        .unwrap_or_else(|| described.key_type.clone());
    let mut item = Item::new(ItemId(env.derived_id(0)), spec.id, title, env.now_ms);
    layout::materialize(&mut item, spec);
    structured::set(&mut item, key::PRIVATE_FIELD, input.private_key);
    structured::set(&mut item, "public-key", Secret::new(described.public_key));
    structured::set(&mut item, "key-type", Secret::new(described.key_type));
    structured::set(
        &mut item,
        "fingerprint",
        Secret::new(described.fingerprint.clone()),
    );
    structured::set(&mut item, "comment", Secret::new(described.comment));
    let id = item.id.clone();
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(item))],
        output: Output {
            id,
            fingerprint: described.fingerprint,
            existing: false,
        },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use ssh_key::private::{Ed25519Keypair, KeypairData};
    use ssh_key::{LineEnding, PrivateKey};

    use crate::items::test_support::apply;
    use crate::model::State;

    fn key_text() -> String {
        PrivateKey::new(
            KeypairData::Ed25519(Ed25519Keypair::from_seed(&[3; 32])),
            "me@laptop",
        )
        .and_then(|k| k.to_openssh(LineEnding::LF))
        .map_or_else(|_| String::new(), |t| t.as_str().to_owned())
    }

    #[test]
    fn saves_a_key_once_and_fills_its_public_parts() {
        let mut state = State::named("personal");
        let out = apply(&mut state, &super::SPEC, json!({ "private_key": key_text() })).unwrap_or_default();
        assert_eq!(out["existing"], false);
        let id = out["id"].as_str().unwrap_or_default().to_owned();
        let item = state.items().find(|i| i.id.0 == id);
        assert_eq!(item.map(|i| i.title.as_str()), Some("me@laptop"));
        let public = item
            .and_then(|i| i.fields.get("public-key"))
            .map(|f| f.value.expose().to_owned());
        assert!(public.is_some_and(|p| p.starts_with("ssh-ed25519 ")));
        let again = apply(&mut state, &super::SPEC, json!({ "private_key": key_text() })).unwrap_or_default();
        assert_eq!(again["existing"], true);
        assert_eq!(state.items().filter(|i| i.item_type == "ssh-key").count(), 1);
    }

    #[test]
    fn refuses_text_that_is_not_a_key() {
        let state = State::named("personal");
        let env = crate::registry::Env::fixed(crate::registry::Caller::Human);
        let result = super::SPEC.run(&state, json!({ "private_key": "hunter2" }), &env);
        assert!(result.is_err());
    }
}
