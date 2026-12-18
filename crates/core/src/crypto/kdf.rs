use hkdf::Hkdf;
use sha2::Sha256;

use super::{CryptoError, KEY_LEN, SymmetricKey};

pub const KEYBUNDLE_INFO: &str = "vault/v1/keybundle";
pub const ATTACHMENT_INFO: &str = "vault/v1/attachment";
pub const RECOVERY_INFO: &str = "vault/v1/recovery";

// 루트 키와 항목 키는 모두 256비트 무작위라 느린 KDF 없이 HKDF로 용도만 나눈다(architecture.md 3.3).
pub fn derive(key: &SymmetricKey, info: &[&[u8]]) -> Result<SymmetricKey, CryptoError> {
    let mut out = zeroize::Zeroizing::new([0u8; KEY_LEN]);
    Hkdf::<Sha256>::new(None, key.expose())
        .expand_multi_info(info, out.as_mut())
        .map_err(|_| CryptoError::KeyLength { expected: KEY_LEN })?;
    SymmetricKey::from_slice(out.as_ref())
}

#[cfg(test)]
mod tests {
    use super::{ATTACHMENT_INFO, KEYBUNDLE_INFO, derive};
    use crate::crypto::test_rng::Counter;
    use crate::crypto::{CryptoError, SymmetricKey};

    #[test]
    fn purposes_give_different_keys() -> Result<(), CryptoError> {
        let root = SymmetricKey::generate(&mut Counter::default())?;
        let bundle = derive(&root, &[KEYBUNDLE_INFO.as_bytes()])?;
        let attachment = derive(&root, &[ATTACHMENT_INFO.as_bytes()])?;
        assert_ne!(bundle.expose(), attachment.expose());
        assert_ne!(bundle.expose(), root.expose());
        Ok(())
    }

    #[test]
    fn is_deterministic() -> Result<(), CryptoError> {
        let root = SymmetricKey::generate(&mut Counter::default())?;
        let info: &[&[u8]] = &[KEYBUNDLE_INFO.as_bytes()];
        assert_eq!(derive(&root, info)?.expose(), derive(&root, info)?.expose());
        Ok(())
    }

    #[test]
    fn matches_an_independent_computation() -> Result<(), CryptoError> {
        // RFC 5869 절차를 Python 표준 hmac으로 따로 계산한 값. IKM = 0x00..0x1f, salt 없음.
        let ikm: Vec<u8> = (0..32).collect();
        let root = SymmetricKey::from_slice(&ikm)?;
        let key = derive(&root, &[KEYBUNDLE_INFO.as_bytes()])?;
        assert_eq!(hex(key.expose()), EXPECTED);
        Ok(())
    }

    const EXPECTED: &str = "9f3cd2d3e7d96095047e2fc19ebcf743f1bb28442125eecae308674dcce9efd2";

    fn hex(bytes: &[u8]) -> String {
        use std::fmt::Write as _;
        bytes.iter().fold(String::new(), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
    }
}
