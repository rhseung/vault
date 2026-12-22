use std::convert::Infallible;
use std::fmt::Write as _;

use hpke::aead::ChaCha20Poly1305;
use hpke::kdf::HkdfSha256;
use hpke::kem::X25519HkdfSha256;
use hpke::{Deserializable, OpModeR, OpModeS, Serializable};
use rand_core::{TryCryptoRng, TryRng};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use super::{AccountKeys, AccountPublicKeys, Context, CryptoError, RecordKind, VaultKey};

pub const SHAREKEY_INFO: &str = "vault/v1/sharekey";
const FINGERPRINT_INFO: &str = "vault/v1/fingerprint";
const SHAREKEY_LAYOUT: u8 = 1;
const ENCAPPED_LEN: usize = 32;
const SIGNATURE_LEN: usize = 64;
// 지문 한 쪽은 30자리. 두 사람의 지문을 정렬해 이으면 60자리 안전 번호가 되고, 둘은 같은 숫자를 본다.
const FINGERPRINT_GROUPS: usize = 6;
const GROUP_DIGITS: u64 = 100_000;
pub const INVITE_PREFIX: &str = "VAULT-MEMBER:";

// 금고 키를 받는 사람의 X25519 공개키로 HPKE 봉인하고, 보낸 사람이 Ed25519로 서명한다(architecture.md 6.4).
// 봉인만 하면 CloudKit에 쓸 수 있는 누구나 가짜 금고 키를 넣을 수 있어서, 지문을 확인한 사람의 서명이 있어야 연다.
//
// 배치: 판(1) | HPKE 캡슐(32) | 서명(64) | 암호문
// AAD: Context{금고, 받는 사람 지문, ShareKey}. 서명은 info | AAD | 캡슐 | 암호문 위에.
#[derive(Debug)]
pub struct ShareKey;

impl ShareKey {
    pub fn record_name(recipient: &AccountPublicKeys) -> String {
        format!("sharekey-{}", key_id(recipient))
    }

    pub fn seal<R: TryCryptoRng + ?Sized>(
        key: &VaultKey,
        vault: &str,
        recipient: &AccountPublicKeys,
        sender: &AccountKeys,
        rng: &mut R,
    ) -> Result<Vec<u8>, CryptoError> {
        let aad = aad(vault, recipient)?;
        let public = <X25519HkdfSha256 as hpke::Kem>::PublicKey::from_bytes(&recipient.exchange)
            .map_err(|_| CryptoError::InvalidKey)?;
        let mut drawn = Drawn::new(rng)?;
        let (encapped, ciphertext) =
            hpke::single_shot_seal_with_rng::<ChaCha20Poly1305, HkdfSha256, X25519HkdfSha256>(
                &OpModeS::Base,
                &public,
                SHAREKEY_INFO.as_bytes(),
                key.expose(),
                &aad,
                &mut drawn,
            )
            .map_err(|_| CryptoError::InvalidKey)?;
        if drawn.ran_out {
            return Err(CryptoError::Entropy);
        }
        let encapped = encapped.to_bytes();
        let signature = sender.sign(&signed(&aad, &encapped, &ciphertext));
        let mut out = Vec::with_capacity(1 + ENCAPPED_LEN + SIGNATURE_LEN + ciphertext.len());
        out.push(SHAREKEY_LAYOUT);
        out.extend_from_slice(&encapped);
        out.extend_from_slice(&signature);
        out.extend_from_slice(&ciphertext);
        Ok(out)
    }

    pub fn open(
        sealed: &[u8],
        vault: &str,
        me: &AccountKeys,
        sender: &AccountPublicKeys,
    ) -> Result<VaultKey, CryptoError> {
        let (&layout, rest) = sealed.split_first().ok_or(CryptoError::Truncated)?;
        if layout != SHAREKEY_LAYOUT {
            return Err(CryptoError::UnsupportedVersion(layout));
        }
        if rest.len() < ENCAPPED_LEN + SIGNATURE_LEN {
            return Err(CryptoError::Truncated);
        }
        let (encapped, rest) = rest.split_at(ENCAPPED_LEN);
        let (signature, ciphertext) = rest.split_at(SIGNATURE_LEN);
        let signature: [u8; SIGNATURE_LEN] = signature.try_into().map_err(|_| CryptoError::Truncated)?;
        let aad = aad(vault, &me.public())?;
        sender.verify(&signed(&aad, encapped, ciphertext), &signature)?;
        let secret = Zeroizing::new(me.exchange_secret().to_bytes());
        let private = <X25519HkdfSha256 as hpke::Kem>::PrivateKey::from_bytes(secret.as_ref())
            .map_err(|_| CryptoError::InvalidKey)?;
        let encapped = <X25519HkdfSha256 as hpke::Kem>::EncappedKey::from_bytes(encapped)
            .map_err(|_| CryptoError::Decrypt)?;
        let plain = Zeroizing::new(
            hpke::single_shot_open::<ChaCha20Poly1305, HkdfSha256, X25519HkdfSha256>(
                &OpModeR::Base,
                &private,
                &encapped,
                SHAREKEY_INFO.as_bytes(),
                ciphertext,
                &aad,
            )
            .map_err(|_| CryptoError::Decrypt)?,
        );
        VaultKey::from_slice(&plain)
    }
}

fn aad(vault: &str, recipient: &AccountPublicKeys) -> Result<Vec<u8>, CryptoError> {
    let record = ShareKey::record_name(recipient);
    Context {
        vault,
        record: &record,
        kind: RecordKind::ShareKey,
    }
    .aad(SHAREKEY_LAYOUT)
}

fn signed(aad: &[u8], encapped: &[u8], ciphertext: &[u8]) -> Vec<u8> {
    let mut message = Vec::with_capacity(SHAREKEY_INFO.len() + aad.len() + encapped.len() + ciphertext.len());
    message.extend_from_slice(SHAREKEY_INFO.as_bytes());
    message.extend_from_slice(aad);
    message.extend_from_slice(encapped);
    message.extend_from_slice(ciphertext);
    message
}

fn digest(keys: &AccountPublicKeys) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(FINGERPRINT_INFO.as_bytes());
    hash.update(keys.exchange);
    hash.update(keys.signing);
    hash.finalize().into()
}

// 레코드 이름에 쓰는 짧은 ID. 사람이 비교하는 값은 fingerprint다.
pub fn key_id(keys: &AccountPublicKeys) -> String {
    digest(keys)[..16]
        .iter()
        .fold(String::with_capacity(32), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
}

// 5바이트씩 끊어 100000으로 나눈 나머지를 다섯 자리로 쓴다. 5바이트(40비트)라 나머지 쏠림은 무시할 만하다.
pub fn fingerprint(keys: &AccountPublicKeys) -> String {
    let digest = digest(keys);
    let mut groups = Vec::with_capacity(FINGERPRINT_GROUPS);
    for chunk in digest.chunks(5).take(FINGERPRINT_GROUPS) {
        let value = chunk.iter().fold(0u64, |acc, byte| (acc << 8) | u64::from(*byte));
        groups.push(format!("{:05}", value % GROUP_DIGITS));
    }
    groups.join(" ")
}

// 두 사람이 같은 순서로 보도록 작은 쪽을 앞에 둔다.
pub fn safety_number(a: &AccountPublicKeys, b: &AccountPublicKeys) -> String {
    let (first, second) = {
        let (fa, fb) = (fingerprint(a), fingerprint(b));
        if fa <= fb { (fa, fb) } else { (fb, fa) }
    };
    format!("{first} {second}")
}

// QR에 넣는 초대 내용. 공개키 둘을 그대로 담아 받는 쪽이 지문을 다시 계산한다.
pub fn invite_code(keys: &AccountPublicKeys) -> String {
    let mut bytes = Vec::with_capacity(64);
    bytes.extend_from_slice(&keys.exchange);
    bytes.extend_from_slice(&keys.signing);
    format!("{INVITE_PREFIX}{}", data_encoding::BASE32_NOPAD.encode(&bytes))
}

pub fn parse_invite_code(code: &str) -> Result<AccountPublicKeys, CryptoError> {
    let body = code
        .trim()
        .strip_prefix(INVITE_PREFIX)
        .ok_or(CryptoError::InvalidKey)?;
    let bytes = data_encoding::BASE32_NOPAD
        .decode(body.as_bytes())
        .map_err(|_| CryptoError::InvalidKey)?;
    if bytes.len() != 64 {
        return Err(CryptoError::InvalidKey);
    }
    let mut keys = AccountPublicKeys {
        exchange: [0; 32],
        signing: [0; 32],
    };
    keys.exchange.copy_from_slice(&bytes[..32]);
    keys.signing.copy_from_slice(&bytes[32..]);
    Ok(keys)
}

// hpke는 실패하지 않는 난수원을 받는다. 필요한 만큼(X25519 임시 키 32바이트) 미리 뽑아 두고,
// 모자라면 표시만 해 두었다가 봉인 결과를 버린다. 패닉으로 끝내지 않기 위해서다.
struct Drawn {
    bytes: Zeroizing<[u8; 64]>,
    used: usize,
    ran_out: bool,
}

impl Drawn {
    fn new<R: TryCryptoRng + ?Sized>(rng: &mut R) -> Result<Self, CryptoError> {
        let mut bytes = Zeroizing::new([0u8; 64]);
        rng.try_fill_bytes(bytes.as_mut())
            .map_err(|_| CryptoError::Entropy)?;
        Ok(Self {
            bytes,
            used: 0,
            ran_out: false,
        })
    }
}

impl TryRng for Drawn {
    type Error = Infallible;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        let mut out = [0; 4];
        self.try_fill_bytes(&mut out)?;
        Ok(u32::from_le_bytes(out))
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        let mut out = [0; 8];
        self.try_fill_bytes(&mut out)?;
        Ok(u64::from_le_bytes(out))
    }

    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Self::Error> {
        let end = self.used + dst.len();
        if let Some(source) = self.bytes.get(self.used..end) {
            dst.copy_from_slice(source);
            self.used = end;
        } else {
            dst.fill(0);
            self.ran_out = true;
        }
        Ok(())
    }
}

impl TryCryptoRng for Drawn {}

#[cfg(test)]
mod tests {
    use super::{ShareKey, fingerprint, invite_code, parse_invite_code, safety_number};
    use crate::crypto::test_rng::Counter;
    use crate::crypto::{AccountKeys, CryptoError, VaultKey};

    fn people() -> Result<(AccountKeys, AccountKeys, AccountKeys), CryptoError> {
        let mut rng = Counter::default();
        Ok((
            AccountKeys::generate(&mut rng)?,
            AccountKeys::generate(&mut rng)?,
            AccountKeys::generate(&mut rng)?,
        ))
    }

    #[test]
    fn only_the_recipient_opens_and_only_from_the_signed_sender() -> Result<(), CryptoError> {
        let (owner, member, stranger) = people()?;
        let mut rng = Counter::default();
        let key = VaultKey::generate(&mut rng)?;
        let sealed = ShareKey::seal(&key, "family", &member.public(), &owner, &mut rng)?;
        let opened = ShareKey::open(&sealed, "family", &member, &owner.public())?;
        assert_eq!(opened.expose(), key.expose());
        assert!(ShareKey::open(&sealed, "family", &stranger, &owner.public()).is_err());
        assert_eq!(
            ShareKey::open(&sealed, "family", &member, &stranger.public()).err(),
            Some(CryptoError::Signature)
        );
        assert!(ShareKey::open(&sealed, "team", &member, &owner.public()).is_err());
        let mut tampered = sealed.clone();
        if let Some(last) = tampered.last_mut() {
            *last ^= 1;
        }
        assert_eq!(
            ShareKey::open(&tampered, "family", &member, &owner.public()).err(),
            Some(CryptoError::Signature)
        );
        Ok(())
    }

    #[test]
    fn a_stranger_cannot_plant_a_key_signed_by_someone_else() -> Result<(), CryptoError> {
        let (owner, member, stranger) = people()?;
        let mut rng = Counter::default();
        let planted = VaultKey::generate(&mut rng)?;
        let sealed = ShareKey::seal(&planted, "family", &member.public(), &stranger, &mut rng)?;
        assert!(ShareKey::open(&sealed, "family", &member, &owner.public()).is_err());
        Ok(())
    }

    #[test]
    fn both_sides_see_the_same_safety_number() -> Result<(), CryptoError> {
        let (owner, member, _) = people()?;
        let number = safety_number(&owner.public(), &member.public());
        assert_eq!(number, safety_number(&member.public(), &owner.public()));
        assert_eq!(number.split(' ').count(), 12);
        assert!(number.split(' ').all(|group| group.len() == 5));
        assert_ne!(fingerprint(&owner.public()), fingerprint(&member.public()));
        Ok(())
    }

    #[test]
    fn invite_code_round_trips_public_keys() -> Result<(), CryptoError> {
        let (owner, _, _) = people()?;
        let code = invite_code(&owner.public());
        assert!(code.starts_with("VAULT-MEMBER:"));
        assert_eq!(parse_invite_code(&code)?, owner.public());
        assert!(parse_invite_code("VAULT-MEMBER:AAAA").is_err());
        assert!(parse_invite_code("nope").is_err());
        Ok(())
    }
}
