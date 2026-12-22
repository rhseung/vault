use std::fmt;

use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use p256::pkcs8::{DecodePrivateKey, EncodePrivateKey};
use rand_core::TryCryptoRng;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use super::CryptoError;

pub const CREDENTIAL_ID_LEN: usize = 16;
pub const ES256: i64 = -7;

pub mod flags {
    pub const USER_PRESENT: u8 = 0x01;
    pub const USER_VERIFIED: u8 = 0x04;
    pub const BACKUP_ELIGIBLE: u8 = 0x08;
    pub const BACKED_UP: u8 = 0x10;
    pub const ATTESTED_CREDENTIAL: u8 = 0x40;

    pub const SYNCED: u8 = USER_PRESENT | USER_VERIFIED | BACKUP_ELIGIBLE | BACKED_UP;
}

pub struct PasskeyKey(SigningKey);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assertion {
    pub authenticator_data: Vec<u8>,
    pub signature: Vec<u8>,
    pub sign_count: u32,
}

impl PasskeyKey {
    /// # Errors
    /// The random source fails.
    pub fn generate<R: TryCryptoRng + ?Sized>(rng: &mut R) -> Result<Self, CryptoError> {
        // 무작위 32바이트가 곡선 위수 이상일 확률은 2^-32 수준이라 몇 번 안에 끝난다.
        for _ in 0..16 {
            let mut scalar = Zeroizing::new([0u8; 32]);
            rng.try_fill_bytes(scalar.as_mut())
                .map_err(|_| CryptoError::Entropy)?;
            if let Ok(key) = SigningKey::from_slice(scalar.as_ref()) {
                return Ok(Self(key));
            }
        }
        Err(CryptoError::Entropy)
    }

    /// # Errors
    /// The bytes are not a P-256 PKCS#8 private key.
    pub fn from_pkcs8_der(der: &[u8]) -> Result<Self, CryptoError> {
        SigningKey::from_pkcs8_der(der)
            .map(Self)
            .map_err(|_| CryptoError::InvalidKey)
    }

    /// # Errors
    /// Encoding fails, which a valid key never does.
    pub fn to_pkcs8_der(&self) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
        let document = self.0.to_pkcs8_der().map_err(|_| CryptoError::InvalidKey)?;
        Ok(Zeroizing::new(document.as_bytes().to_vec()))
    }

    #[must_use]
    pub fn cose_public_key(&self) -> Vec<u8> {
        let point = self.0.verifying_key().to_sec1_point(false);
        let x = point.x().map_or(&[][..], AsRef::as_ref);
        let y = point.y().map_or(&[][..], AsRef::as_ref);
        let mut out = Vec::with_capacity(77);
        cbor::map(&mut out, 5);
        cbor::int(&mut out, 1);
        cbor::int(&mut out, 2);
        cbor::int(&mut out, 3);
        cbor::int(&mut out, ES256);
        cbor::int(&mut out, -1);
        cbor::int(&mut out, 1);
        cbor::int(&mut out, -2);
        cbor::bytes(&mut out, x);
        cbor::int(&mut out, -3);
        cbor::bytes(&mut out, y);
        out
    }

    // 브라우저의 getPublicKey()가 돌려주는 SubjectPublicKeyInfo DER.
    #[must_use]
    pub fn public_key_der(&self) -> Vec<u8> {
        use p256::pkcs8::EncodePublicKey as _;
        self.0
            .verifying_key()
            .to_public_key_der()
            .map_or_else(|_| Vec::new(), |doc| doc.as_bytes().to_vec())
    }

    #[must_use]
    pub fn attested_data(&self, rp_id: &str, credential_id: &[u8], aaguid: &[u8; 16], flags: u8) -> Vec<u8> {
        let mut auth_data = authenticator_data(rp_id, flags | flags::ATTESTED_CREDENTIAL, 0);
        auth_data.extend_from_slice(aaguid);
        auth_data.extend_from_slice(
            &u16::try_from(credential_id.len())
                .unwrap_or(u16::MAX)
                .to_be_bytes(),
        );
        auth_data.extend_from_slice(credential_id);
        auth_data.extend_from_slice(&self.cose_public_key());
        auth_data
    }

    #[must_use]
    pub fn attestation_object(
        &self,
        rp_id: &str,
        credential_id: &[u8],
        aaguid: &[u8; 16],
        flags: u8,
    ) -> Vec<u8> {
        let auth_data = self.attested_data(rp_id, credential_id, aaguid, flags);

        let mut out = Vec::with_capacity(auth_data.len() + 32);
        cbor::map(&mut out, 3);
        cbor::text(&mut out, "fmt");
        cbor::text(&mut out, "none");
        cbor::text(&mut out, "attStmt");
        cbor::map(&mut out, 0);
        cbor::text(&mut out, "authData");
        cbor::bytes(&mut out, &auth_data);
        out
    }

    #[must_use]
    pub fn assert(
        &self,
        rp_id: &str,
        client_data_hash: &[u8; 32],
        flags: u8,
        stored_count: u32,
    ) -> Assertion {
        let sign_count = next_sign_count(stored_count);
        let authenticator_data = authenticator_data(rp_id, flags, sign_count);
        let mut message = authenticator_data.clone();
        message.extend_from_slice(client_data_hash);
        let signature: Signature = self.0.sign(&message);
        Assertion {
            authenticator_data,
            signature: signature.to_der().to_bytes().into_vec(),
            sign_count,
        }
    }
}

impl fmt::Debug for PasskeyKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PasskeyKey(***)")
    }
}

/// # Errors
/// The random source fails.
pub fn generate_credential_id<R: TryCryptoRng + ?Sized>(
    rng: &mut R,
) -> Result<[u8; CREDENTIAL_ID_LEN], CryptoError> {
    let mut id = [0u8; CREDENTIAL_ID_LEN];
    rng.try_fill_bytes(&mut id).map_err(|_| CryptoError::Entropy)?;
    Ok(id)
}

// 동기화 패스키는 여러 기기가 같은 키로 서명해 카운터를 단조 증가시킬 수 없다. 그래서 0으로 만든 키는 0을
// 유지해 RP가 카운터를 보지 않게 하고, 가져온 패스키처럼 이미 0이 아닌 값만 올린다. 병합은 최댓값을 쓴다.
#[must_use]
pub fn next_sign_count(stored: u32) -> u32 {
    if stored == 0 { 0 } else { stored.saturating_add(1) }
}

fn authenticator_data(rp_id: &str, flags: u8, sign_count: u32) -> Vec<u8> {
    let mut data = Vec::with_capacity(37);
    data.extend_from_slice(&Sha256::digest(rp_id.as_bytes()));
    data.push(flags);
    data.extend_from_slice(&sign_count.to_be_bytes());
    data
}

mod cbor {
    fn head(out: &mut Vec<u8>, major: u8, len: u64) {
        let major = major << 5;
        match len {
            0..=23 => out.push(major | u8::try_from(len).unwrap_or_default()),
            24..=0xff => {
                out.push(major | 0x18);
                out.push(u8::try_from(len).unwrap_or_default());
            }
            0x100..=0xffff => {
                out.push(major | 0x19);
                out.extend_from_slice(&u16::try_from(len).unwrap_or_default().to_be_bytes());
            }
            _ => {
                out.push(major | 0x1a);
                out.extend_from_slice(&u32::try_from(len).unwrap_or(u32::MAX).to_be_bytes());
            }
        }
    }

    pub fn int(out: &mut Vec<u8>, value: i64) {
        if value >= 0 {
            head(out, 0, value.unsigned_abs());
        } else {
            head(out, 1, (value + 1).unsigned_abs());
        }
    }

    pub fn bytes(out: &mut Vec<u8>, value: &[u8]) {
        head(out, 2, value.len() as u64);
        out.extend_from_slice(value);
    }

    pub fn text(out: &mut Vec<u8>, value: &str) {
        head(out, 3, value.len() as u64);
        out.extend_from_slice(value.as_bytes());
    }

    pub fn map(out: &mut Vec<u8>, len: u64) {
        head(out, 5, len);
    }
}

#[cfg(test)]
mod tests {
    use p256::ecdsa::signature::Verifier;
    use p256::ecdsa::{DerSignature, VerifyingKey};
    use sha2::{Digest, Sha256};

    use super::{PasskeyKey, flags, generate_credential_id, next_sign_count};
    use crate::crypto::CryptoError;
    use crate::crypto::test_rng::{Broken, Counter};

    const RP: &str = "example.com";

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn key() -> Result<PasskeyKey, CryptoError> {
        PasskeyKey::generate(&mut Counter::default())
    }

    fn verifying_key(key: &PasskeyKey) -> Result<VerifyingKey, p256::ecdsa::Error> {
        let cose = key.cose_public_key();
        let mut point = vec![0x04];
        point.extend_from_slice(&cose[10..42]);
        point.extend_from_slice(&cose[45..77]);
        VerifyingKey::from_sec1_bytes(&point)
    }

    #[test]
    fn assertion_verifies_over_auth_data_and_client_hash() -> TestResult {
        let key = key()?;
        let client_hash: [u8; 32] = Sha256::digest(b"{\"type\":\"webauthn.get\"}").into();
        let assertion = key.assert(RP, &client_hash, flags::SYNCED, 0);

        assert_eq!(
            &assertion.authenticator_data[..32],
            Sha256::digest(RP.as_bytes()).as_slice()
        );
        assert_eq!(assertion.authenticator_data[32], flags::SYNCED);
        assert_eq!(&assertion.authenticator_data[33..37], &[0, 0, 0, 0]);

        let mut message = assertion.authenticator_data.clone();
        message.extend_from_slice(&client_hash);
        let signature = DerSignature::try_from(assertion.signature.as_slice())?;
        verifying_key(&key)?.verify(&message, &signature)?;

        let mut tampered = message.clone();
        tampered[0] ^= 1;
        assert!(verifying_key(&key)?.verify(&tampered, &signature).is_err());
        Ok(())
    }

    #[test]
    fn sign_counter_stays_zero_for_synced_keys() -> TestResult {
        assert_eq!(next_sign_count(0), 0);
        assert_eq!(next_sign_count(41), 42);
        assert_eq!(next_sign_count(u32::MAX), u32::MAX);
        let assertion = key()?.assert(RP, &[0; 32], flags::SYNCED, 7);
        assert_eq!(assertion.sign_count, 8);
        assert_eq!(&assertion.authenticator_data[33..37], &[0, 0, 0, 8]);
        Ok(())
    }

    #[test]
    fn cose_key_layout() -> TestResult {
        let cose = key()?.cose_public_key();
        assert_eq!(cose.len(), 77);
        assert_eq!(
            &cose[..10],
            &[0xa5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21, 0x58, 0x20]
        );
        assert_eq!(&cose[42..45], &[0x22, 0x58, 0x20]);
        Ok(())
    }

    #[test]
    fn attestation_object_carries_credential() -> TestResult {
        let key = key()?;
        let id = generate_credential_id(&mut Counter::default())?;
        let aaguid = [0xaa; 16];
        let object = key.attestation_object(RP, &id, &aaguid, flags::SYNCED);

        let header: &[u8] = &[
            0xa3, 0x63, b'f', b'm', b't', 0x64, b'n', b'o', b'n', b'e', 0x67, b'a', b't', b't', b'S', b't',
            b'm', b't', 0xa0, 0x68, b'a', b'u', b't', b'h', b'D', b'a', b't', b'a', 0x58,
        ];
        assert_eq!(&object[..header.len()], header);
        let auth_data = &object[header.len() + 1..];
        assert_eq!(usize::from(object[header.len()]), auth_data.len());
        assert_eq!(auth_data[32], flags::SYNCED | flags::ATTESTED_CREDENTIAL);
        assert_eq!(&auth_data[33..37], &[0, 0, 0, 0]);
        assert_eq!(&auth_data[37..53], &aaguid);
        assert_eq!(&auth_data[53..55], &[0, 16]);
        assert_eq!(&auth_data[55..71], &id);
        assert_eq!(&auth_data[71..], key.cose_public_key().as_slice());
        Ok(())
    }

    #[test]
    fn pkcs8_round_trip() -> TestResult {
        let key = key()?;
        let der = key.to_pkcs8_der()?;
        let restored = PasskeyKey::from_pkcs8_der(&der)?;
        assert_eq!(restored.cose_public_key(), key.cose_public_key());
        assert!(matches!(
            PasskeyKey::from_pkcs8_der(b"nope"),
            Err(CryptoError::InvalidKey)
        ));
        Ok(())
    }

    #[test]
    fn failures_and_formatting() -> TestResult {
        assert!(matches!(
            PasskeyKey::generate(&mut Broken),
            Err(CryptoError::Entropy)
        ));
        assert_eq!(generate_credential_id(&mut Broken), Err(CryptoError::Entropy));
        assert_eq!(format!("{:?}", key()?), "PasskeyKey(***)");
        Ok(())
    }
}
