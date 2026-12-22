use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use zeroize::Zeroizing;

use super::kdf::derive;
use super::{CryptoError, KEY_LEN, NONCE_LEN, SymmetricKey, TAG_LEN};

pub const LINK_INFO: &str = "vault/v1/link";
const LINK_LAYOUT: u8 = 1;
const ID_LEN: usize = 16;

// 일회용 공유 링크(architecture.md 6.6). 키는 URL 조각(# 뒤)에만 있고 CloudKit 공개 DB에는 암호문만 올린다.
// 받는 쪽 웹 페이지가 같은 형식을 풀어야 해서, 금고 레코드의 Context AAD 대신 정해진 짧은 AAD를 쓴다.
//
// 배치: 판(1) | nonce(24) | XChaCha20-Poly1305 암호문
// AAD: "vault/v1/link" | 0 | 레코드 ID
pub struct SealedLink {
    pub id: String,
    pub key: SymmetricKey,
    pub sealed: Vec<u8>,
}

impl std::fmt::Debug for SealedLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SealedLink")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl SealedLink {
    // 호출자가 준 32바이트 난수 하나에서 키, nonce, 레코드 ID를 HKDF로 나눈다. 셋이 서로 드러나지 않는다.
    pub fn seal(entropy: &[u8; 32], plaintext: &[u8]) -> Result<Self, CryptoError> {
        if entropy.iter().all(|b| *b == 0) {
            return Err(CryptoError::Entropy);
        }
        let root = SymmetricKey::from_slice(entropy)?;
        let key = derive(&root, &[LINK_INFO.as_bytes(), b"key"])?;
        let nonce_bytes = derive(&root, &[LINK_INFO.as_bytes(), b"nonce"])?;
        let id_bytes = derive(&root, &[LINK_INFO.as_bytes(), b"id"])?;
        let id = data_encoding::BASE32_NOPAD
            .encode(&id_bytes.expose()[..ID_LEN])
            .to_lowercase();
        let nonce =
            XNonce::try_from(&nonce_bytes.expose()[..NONCE_LEN]).map_err(|_| CryptoError::Truncated)?;
        let body = XChaCha20Poly1305::new(key.expose().into())
            .encrypt(
                &nonce,
                Payload {
                    msg: plaintext,
                    aad: &aad(&id),
                },
            )
            .map_err(|_| CryptoError::Decrypt)?;
        let mut sealed = Vec::with_capacity(1 + NONCE_LEN + body.len());
        sealed.push(LINK_LAYOUT);
        sealed.extend_from_slice(&nonce);
        sealed.extend_from_slice(&body);
        Ok(Self { id, key, sealed })
    }

    pub fn fragment(&self) -> String {
        format!(
            "{}.{}",
            self.id,
            data_encoding::BASE64URL_NOPAD.encode(self.key.expose())
        )
    }

    pub fn open(fragment: &str, sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
        let (id, key) = fragment.split_once('.').ok_or(CryptoError::InvalidKey)?;
        let key = Zeroizing::new(
            data_encoding::BASE64URL_NOPAD
                .decode(key.as_bytes())
                .map_err(|_| CryptoError::InvalidKey)?,
        );
        if key.len() != KEY_LEN {
            return Err(CryptoError::InvalidKey);
        }
        let (&layout, rest) = sealed.split_first().ok_or(CryptoError::Truncated)?;
        if layout != LINK_LAYOUT {
            return Err(CryptoError::UnsupportedVersion(layout));
        }
        if rest.len() < NONCE_LEN + TAG_LEN {
            return Err(CryptoError::Truncated);
        }
        let (nonce, body) = rest.split_at(NONCE_LEN);
        let nonce = XNonce::try_from(nonce).map_err(|_| CryptoError::Truncated)?;
        XChaCha20Poly1305::new_from_slice(&key)
            .map_err(|_| CryptoError::InvalidKey)?
            .decrypt(
                &nonce,
                Payload {
                    msg: body,
                    aad: &aad(id),
                },
            )
            .map(Zeroizing::new)
            .map_err(|_| CryptoError::Decrypt)
    }
}

fn aad(id: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(LINK_INFO.len() + 1 + id.len());
    out.extend_from_slice(LINK_INFO.as_bytes());
    out.push(0);
    out.extend_from_slice(id.as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::SealedLink;
    use crate::crypto::CryptoError;

    #[test]
    fn the_fragment_opens_only_its_own_record() -> Result<(), CryptoError> {
        let link = SealedLink::seal(&[7; 32], b"{\"title\":\"Wi-Fi\"}")?;
        assert_eq!(link.id.len(), 26);
        let opened = SealedLink::open(&link.fragment(), &link.sealed)?;
        assert_eq!(opened.as_slice(), b"{\"title\":\"Wi-Fi\"}");

        let other = SealedLink::seal(&[8; 32], b"{}")?;
        assert_ne!(other.id, link.id);
        let swapped = format!(
            "{}.{}",
            other.id,
            link.fragment().split_once('.').map_or("", |(_, k)| k)
        );
        assert_eq!(
            SealedLink::open(&swapped, &link.sealed).err(),
            Some(CryptoError::Decrypt)
        );
        assert_eq!(
            SealedLink::open(&other.fragment(), &link.sealed).err(),
            Some(CryptoError::Decrypt)
        );
        Ok(())
    }

    #[test]
    fn refuses_zero_entropy_and_odd_fragments() {
        assert_eq!(SealedLink::seal(&[0; 32], b"x").err(), Some(CryptoError::Entropy));
        assert_eq!(SealedLink::open("abc", &[1]).err(), Some(CryptoError::InvalidKey));
        assert_eq!(
            SealedLink::open("abc.AAAA", &[1]).err(),
            Some(CryptoError::InvalidKey)
        );
    }
}
