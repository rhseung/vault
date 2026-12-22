use ssh_key::encoding::Encode as _;
use ssh_key::private::KeypairData;
use ssh_key::{HashAlg, PrivateKey};
use zeroize::Zeroizing;

use super::agent::{RSA_SHA2_256, RSA_SHA2_512};
use crate::model::{Item, State};

pub const ITEM_TYPE: &str = "ssh-key";
pub const PRIVATE_FIELD: &str = "private-key";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KeyError {
    #[error("the private key is not an OpenSSH key")]
    Format,
    #[error("the private key is encrypted; store it without a passphrase")]
    Encrypted,
    #[error("signing failed")]
    Sign,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub item: String,
    pub title: String,
    pub blob: Vec<u8>,
    pub comment: String,
    pub fingerprint: String,
}

fn parse(text: &str) -> Result<PrivateKey, KeyError> {
    let key = PrivateKey::from_openssh(text.trim()).map_err(|_| KeyError::Format)?;
    if key.is_encrypted() {
        return Err(KeyError::Encrypted);
    }
    Ok(key)
}

#[derive(Debug)]
pub struct Described {
    pub public_key: String,
    pub key_type: String,
    pub fingerprint: String,
    pub comment: String,
}

pub fn describe(text: &str) -> Result<Described, KeyError> {
    let key = parse(text)?;
    let public = key.public_key();
    Ok(Described {
        public_key: public.to_openssh().map_err(|_| KeyError::Format)?,
        key_type: public.algorithm().as_str().to_owned(),
        fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
        comment: key.comment().as_str_lossy().to_owned(),
    })
}

fn private_text(item: &Item) -> Option<&str> {
    (item.item_type == ITEM_TYPE)
        .then(|| item.fields.get(PRIVATE_FIELD))
        .flatten()
        .map(|f| f.value.expose())
        .filter(|v| !v.trim().is_empty())
}

pub fn public_blob(key: &PrivateKey) -> Vec<u8> {
    key.public_key().key_data().encode_vec().unwrap_or_default()
}

// 읽지 못하는 키는 목록에서 빼고 넘어간다. 한 항목 때문에 에이전트 전체가 멈추면 안 된다.
pub fn list(state: &State) -> Vec<Listed> {
    state
        .items()
        .filter_map(|item| {
            let key = parse(private_text(item)?).ok()?;
            let comment = item
                .fields
                .get("comment")
                .map(|f| f.value.expose().to_owned())
                .filter(|c| !c.is_empty())
                .unwrap_or_else(|| item.title.clone());
            Some(Listed {
                item: item.id.0.clone(),
                title: item.title.clone(),
                blob: public_blob(&key),
                comment,
                fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
            })
        })
        .collect()
}

pub fn find<'a>(state: &'a State, blob: &[u8]) -> Option<&'a Item> {
    state.items().find(|item| {
        private_text(item)
            .and_then(|text| parse(text).ok())
            .is_some_and(|key| public_blob(&key) == blob)
    })
}

// 돌려주는 것은 SSH 서명 형식(알고리즘 이름 + 서명 바이트)이다.
pub fn sign(item: &Item, data: &[u8], flags: u32) -> Result<Vec<u8>, KeyError> {
    let key = parse(private_text(item).ok_or(KeyError::Format)?)?;
    let signature = match key.key_data() {
        KeypairData::Rsa(rsa) => {
            let hash = if flags & RSA_SHA2_512 != 0 {
                HashAlg::Sha512
            } else if flags & RSA_SHA2_256 != 0 {
                HashAlg::Sha256
            } else {
                // ssh-rsa(SHA-1) 서명은 만들지 않는다. 요즘 클라이언트는 rsa-sha2 플래그를 보낸다.
                return Err(KeyError::Sign);
            };
            signature::Signer::try_sign(&(rsa, Some(hash)), data).map_err(|_| KeyError::Sign)?
        }
        other => signature::Signer::try_sign(other, data).map_err(|_| KeyError::Sign)?,
    };
    let encoded = Zeroizing::new(signature.encode_vec().map_err(|_| KeyError::Sign)?);
    Ok(encoded.to_vec())
}

#[cfg(test)]
mod tests {
    use ssh_key::{PublicKey, Signature};

    use super::*;
    use crate::model::{Effect, Field, ItemId};

    fn test_key() -> Zeroizing<String> {
        let pair = ssh_key::private::Ed25519Keypair::from_seed(&[7; 32]);
        PrivateKey::new(KeypairData::Ed25519(pair), "test@vault")
            .and_then(|k| k.to_openssh(ssh_key::LineEnding::LF))
            .unwrap_or_default()
    }

    fn state() -> State {
        let mut state = State::named("personal");
        let mut item = Item::new(ItemId("git".into()), ITEM_TYPE, "GitHub", 1);
        item.fields
            .insert(PRIVATE_FIELD.into(), Field::new(test_key().as_str().to_owned()));
        state.apply(&Effect::PutItem(Box::new(item)));
        let mut broken = Item::new(ItemId("broken".into()), ITEM_TYPE, "Old", 1);
        broken
            .fields
            .insert(PRIVATE_FIELD.into(), Field::new("not a key"));
        state.apply(&Effect::PutItem(Box::new(broken)));
        state
    }

    #[test]
    fn lists_readable_keys_and_signs() -> Result<(), Box<dyn std::error::Error>> {
        let state = state();
        let keys = list(&state);
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].comment, "GitHub");
        assert!(keys[0].fingerprint.starts_with("SHA256:"));

        let item = find(&state, &keys[0].blob).ok_or("key not found")?;
        let blob = sign(item, b"session data", 0)?;
        let signature = Signature::try_from(blob.as_slice())?;
        let public = PublicKey::from_bytes(&keys[0].blob)?;
        signature::Verifier::verify(public.key_data(), b"session data", &signature)?;
        assert!(find(&state, b"other").is_none());
        Ok(())
    }

    #[test]
    fn rejects_bad_keys() {
        assert_eq!(parse("nope").err(), Some(KeyError::Format));
    }
}
