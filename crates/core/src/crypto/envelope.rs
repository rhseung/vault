use rand_core::TryCryptoRng;
use zeroize::Zeroizing;

use super::{Context, CryptoError, SymmetricKey};

pub const FORMAT_VERSION: u8 = 1;
pub const NONCE_LEN: usize = 24;
pub const TAG_LEN: usize = 16;

pub fn seal<R: TryCryptoRng + ?Sized>(
    key: &SymmetricKey,
    context: &Context<'_>,
    plaintext: &[u8],
    rng: &mut R,
) -> Result<Vec<u8>, CryptoError> {
    v1::seal(key, context, plaintext, rng)
}

// 형식이 바뀌어도 이미 CloudKit에 올라간 옛 암호문을 읽을 수 있게 버전마다 해석기를 남긴다.
pub fn open(
    key: &SymmetricKey,
    context: &Context<'_>,
    sealed: &[u8],
) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    match sealed.first() {
        Some(&v1::VERSION) => v1::open(key, context, sealed),
        Some(&version) => Err(CryptoError::UnsupportedVersion(version)),
        None => Err(CryptoError::Truncated),
    }
}

mod v1 {
    use chacha20poly1305::aead::{Aead, KeyInit, Payload};
    use chacha20poly1305::{XChaCha20Poly1305, XNonce};
    use rand_core::TryCryptoRng;
    use zeroize::Zeroizing;

    use super::{NONCE_LEN, TAG_LEN};
    use crate::crypto::{Context, CryptoError, SymmetricKey};

    pub const VERSION: u8 = 1;

    fn cipher(key: &SymmetricKey) -> XChaCha20Poly1305 {
        XChaCha20Poly1305::new(key.expose().into())
    }

    pub fn seal<R: TryCryptoRng + ?Sized>(
        key: &SymmetricKey,
        context: &Context<'_>,
        plaintext: &[u8],
        rng: &mut R,
    ) -> Result<Vec<u8>, CryptoError> {
        let aad = context.aad(VERSION)?;
        let mut nonce = XNonce::default();
        rng.try_fill_bytes(&mut nonce).map_err(|_| CryptoError::Entropy)?;
        let body = cipher(key)
            .encrypt(
                &nonce,
                Payload {
                    msg: plaintext,
                    aad: &aad,
                },
            )
            .map_err(|_| CryptoError::Decrypt)?;
        let mut sealed = Vec::with_capacity(1 + NONCE_LEN + body.len());
        sealed.push(VERSION);
        sealed.extend_from_slice(&nonce);
        sealed.extend_from_slice(&body);
        Ok(sealed)
    }

    pub fn open(
        key: &SymmetricKey,
        context: &Context<'_>,
        sealed: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
        let rest = sealed.get(1..).ok_or(CryptoError::Truncated)?;
        if rest.len() < NONCE_LEN + TAG_LEN {
            return Err(CryptoError::Truncated);
        }
        let (nonce, body) = rest.split_at(NONCE_LEN);
        let nonce = XNonce::try_from(nonce).map_err(|_| CryptoError::Truncated)?;
        let aad = context.aad(VERSION)?;
        cipher(key)
            .decrypt(&nonce, Payload { msg: body, aad: &aad })
            .map(Zeroizing::new)
            .map_err(|_| CryptoError::Decrypt)
    }
}

#[cfg(test)]
mod tests {
    use super::{FORMAT_VERSION, NONCE_LEN, TAG_LEN, open, seal};
    use crate::crypto::test_rng::{Broken, Counter};
    use crate::crypto::{Context, CryptoError, RecordKind, SymmetricKey};

    const ITEM: Context<'static> = Context {
        vault: "vault-a",
        record: "item-1",
        kind: RecordKind::Item,
    };

    fn key(rng: &mut Counter) -> Result<SymmetricKey, CryptoError> {
        SymmetricKey::generate(rng)
    }

    #[test]
    fn round_trips() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let key = key(&mut rng)?;
        let sealed = seal(&key, &ITEM, b"hunter2", &mut rng)?;
        assert_eq!(open(&key, &ITEM, &sealed)?.as_slice(), b"hunter2");
        Ok(())
    }

    #[test]
    fn round_trips_empty_plaintext() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let key = key(&mut rng)?;
        let sealed = seal(&key, &ITEM, b"", &mut rng)?;
        assert!(open(&key, &ITEM, &sealed)?.is_empty());
        Ok(())
    }

    #[test]
    fn layout_is_version_nonce_body_and_tag() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let key = key(&mut rng)?;
        let sealed = seal(&key, &ITEM, b"hunter2", &mut rng)?;
        assert_eq!(sealed.len(), 1 + NONCE_LEN + 7 + TAG_LEN);
        assert_eq!(sealed[0], FORMAT_VERSION);
        let expected_nonce: Vec<u8> = (33..=56).collect();
        assert_eq!(&sealed[1..=NONCE_LEN], expected_nonce.as_slice());
        Ok(())
    }

    #[test]
    fn draws_a_fresh_nonce_every_time() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let key = key(&mut rng)?;
        let first = seal(&key, &ITEM, b"same", &mut rng)?;
        let second = seal(&key, &ITEM, b"same", &mut rng)?;
        assert_ne!(first[1..=NONCE_LEN], second[1..=NONCE_LEN]);
        assert_ne!(first, second);
        Ok(())
    }

    #[test]
    fn rejects_another_key() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let sealed = seal(&key(&mut rng)?, &ITEM, b"hunter2", &mut rng)?;
        let other = key(&mut rng)?;
        assert_eq!(open(&other, &ITEM, &sealed).err(), Some(CryptoError::Decrypt));
        Ok(())
    }

    #[test]
    fn rejects_a_swapped_record() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let key = key(&mut rng)?;
        let sealed = seal(&key, &ITEM, b"hunter2", &mut rng)?;
        let swapped = Context {
            record: "item-2",
            ..ITEM
        };
        assert_eq!(open(&key, &swapped, &sealed).err(), Some(CryptoError::Decrypt));
        Ok(())
    }

    #[test]
    fn rejects_a_record_moved_to_another_vault() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let key = key(&mut rng)?;
        let sealed = seal(&key, &ITEM, b"hunter2", &mut rng)?;
        let moved = Context {
            vault: "vault-b",
            ..ITEM
        };
        assert_eq!(open(&key, &moved, &sealed).err(), Some(CryptoError::Decrypt));
        Ok(())
    }

    #[test]
    fn rejects_another_record_kind() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let key = key(&mut rng)?;
        let sealed = seal(&key, &ITEM, b"hunter2", &mut rng)?;
        let item_key = Context {
            kind: RecordKind::ItemKey,
            ..ITEM
        };
        assert_eq!(open(&key, &item_key, &sealed).err(), Some(CryptoError::Decrypt));
        Ok(())
    }

    #[test]
    fn ids_cannot_slide_between_vault_and_record() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let key = key(&mut rng)?;
        let ab_c = Context {
            vault: "ab",
            record: "c",
            kind: RecordKind::Item,
        };
        let a_bc = Context {
            vault: "a",
            record: "bc",
            kind: RecordKind::Item,
        };
        let sealed = seal(&key, &ab_c, b"hunter2", &mut rng)?;
        assert_eq!(open(&key, &a_bc, &sealed).err(), Some(CryptoError::Decrypt));
        Ok(())
    }

    #[test]
    fn rejects_any_flipped_byte() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let key = key(&mut rng)?;
        let sealed = seal(&key, &ITEM, b"hunter2", &mut rng)?;
        for i in 1..sealed.len() {
            let mut tampered = sealed.clone();
            tampered[i] ^= 0x01;
            assert_eq!(open(&key, &ITEM, &tampered).err(), Some(CryptoError::Decrypt));
        }
        Ok(())
    }

    #[test]
    fn rejects_unknown_versions() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let key = key(&mut rng)?;
        let mut sealed = seal(&key, &ITEM, b"hunter2", &mut rng)?;
        sealed[0] = 2;
        assert_eq!(
            open(&key, &ITEM, &sealed).err(),
            Some(CryptoError::UnsupportedVersion(2))
        );
        Ok(())
    }

    #[test]
    fn rejects_truncated_input() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let key = key(&mut rng)?;
        let sealed = seal(&key, &ITEM, b"", &mut rng)?;
        assert_eq!(open(&key, &ITEM, &[]).err(), Some(CryptoError::Truncated));
        assert_eq!(
            open(&key, &ITEM, &sealed[..sealed.len() - 1]).err(),
            Some(CryptoError::Truncated)
        );
        Ok(())
    }

    #[test]
    fn reports_a_broken_random_source() -> Result<(), CryptoError> {
        let key = key(&mut Counter::default())?;
        assert_eq!(
            seal(&key, &ITEM, b"hunter2", &mut Broken).err(),
            Some(CryptoError::Entropy)
        );
        Ok(())
    }
}
