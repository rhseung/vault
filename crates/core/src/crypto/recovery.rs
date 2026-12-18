use std::fmt;

use rand_core::TryCryptoRng;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use super::kdf::{RECOVERY_INFO, derive};
use super::{Context, CryptoError, KEY_LEN, RecordKind, RootKey, SymmetricKey, open, seal};

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
pub const RECOVERY_KEY_CHARS: usize = 52;
const GROUP: usize = 4;
const QR_PREFIX: &str = "VAULT-RECOVERY:";
const SLOT_RECORD: &str = "recovery";

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RecoveryKeyError {
    #[error("recovery key must have {RECOVERY_KEY_CHARS} characters")]
    Length,
    #[error("recovery key has a character outside Crockford Base32")]
    Character,
    #[error("recovery key has a typo")]
    Checksum,
}

pub struct RecoveryKey(SymmetricKey);

impl RecoveryKey {
    /// # Errors
    /// The random source fails.
    pub fn generate<R: TryCryptoRng + ?Sized>(rng: &mut R) -> Result<Self, CryptoError> {
        SymmetricKey::generate(rng).map(Self)
    }

    // 256비트를 5비트씩 끊으면 52자에 4비트가 남는다. 남는 4비트에 키 해시를 넣어 옮겨 적을 때 생긴 오타를 잡는다.
    #[must_use]
    pub fn to_text(&self) -> Zeroizing<String> {
        let key = self.0.expose();
        let mut bits = Zeroizing::new([0u8; KEY_LEN + 1]);
        bits[..KEY_LEN].copy_from_slice(key);
        bits[KEY_LEN] = checksum(key) << 4;

        let mut out = Zeroizing::new(String::with_capacity(
            RECOVERY_KEY_CHARS + RECOVERY_KEY_CHARS / GROUP,
        ));
        for index in 0..RECOVERY_KEY_CHARS {
            if index > 0 && index % GROUP == 0 {
                out.push('-');
            }
            out.push(char::from(
                ALPHABET[usize::from(five_bits(bits.as_ref(), index * 5))],
            ));
        }
        out
    }

    #[must_use]
    pub fn to_qr_payload(&self) -> Zeroizing<String> {
        let text = self.to_text();
        let mut out = Zeroizing::new(String::with_capacity(QR_PREFIX.len() + RECOVERY_KEY_CHARS));
        out.push_str(QR_PREFIX);
        out.extend(text.chars().filter(|c| *c != '-'));
        out
    }

    /// Accepts typed text (any case, spaces or hyphens, `I`/`L` for 1, `O` for 0) and QR payloads.
    ///
    /// # Errors
    /// The text is not 52 Crockford characters or its checksum does not match.
    pub fn parse(text: &str) -> Result<Self, RecoveryKeyError> {
        let body = text.trim();
        let body = body
            .get(..QR_PREFIX.len())
            .filter(|head| head.eq_ignore_ascii_case(QR_PREFIX))
            .map_or(body, |_| &body[QR_PREFIX.len()..]);

        let mut bits = Zeroizing::new([0u8; KEY_LEN + 1]);
        let mut count = 0;
        for c in body.chars().filter(|c| !c.is_whitespace() && *c != '-') {
            let value = symbol(c).ok_or(RecoveryKeyError::Character)?;
            if count >= RECOVERY_KEY_CHARS {
                return Err(RecoveryKeyError::Length);
            }
            put_five_bits(bits.as_mut(), count * 5, value);
            count += 1;
        }
        if count != RECOVERY_KEY_CHARS {
            return Err(RecoveryKeyError::Length);
        }
        let key = SymmetricKey::from_slice(&bits[..KEY_LEN]).map_err(|_| RecoveryKeyError::Length)?;
        if bits[KEY_LEN] != checksum(key.expose()) << 4 {
            return Err(RecoveryKeyError::Checksum);
        }
        Ok(Self(key))
    }

    fn slot_key(&self) -> Result<SymmetricKey, CryptoError> {
        derive(&self.0, &[RECOVERY_INFO.as_bytes()])
    }
}

impl fmt::Debug for RecoveryKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RecoveryKey(***)")
    }
}

#[derive(Debug)]
pub struct RecoverySlot;

impl RecoverySlot {
    /// # Errors
    /// The random source fails.
    pub fn seal<R: TryCryptoRng + ?Sized>(
        root: &RootKey,
        recovery: &RecoveryKey,
        account: &str,
        rng: &mut R,
    ) -> Result<Vec<u8>, CryptoError> {
        seal(&recovery.slot_key()?, &slot_context(account), root.expose(), rng)
    }

    /// # Errors
    /// The recovery key is not the one this slot was sealed with, or the slot was altered or moved.
    pub fn open(recovery: &RecoveryKey, account: &str, sealed: &[u8]) -> Result<RootKey, CryptoError> {
        let root = open(&recovery.slot_key()?, &slot_context(account), sealed)?;
        RootKey::from_slice(&root)
    }
}

fn slot_context(account: &str) -> Context<'_> {
    Context {
        vault: account,
        record: SLOT_RECORD,
        kind: RecordKind::RecoverySlot,
    }
}

fn checksum(key: &[u8; KEY_LEN]) -> u8 {
    Sha256::digest(key)[0] >> 4
}

fn five_bits(bytes: &[u8], bit: usize) -> u8 {
    let byte = bit / 8;
    let pair = u16::from(bytes[byte]) << 8 | u16::from(bytes.get(byte + 1).copied().unwrap_or_default());
    let shift = 11 - (bit % 8);
    u8::try_from((pair >> shift) & 0x1f).unwrap_or_default()
}

fn put_five_bits(bytes: &mut [u8], bit: usize, value: u8) {
    let byte = bit / 8;
    let shift = 11 - (bit % 8);
    let pair = u16::from(value) << shift;
    let [high, low] = pair.to_be_bytes();
    bytes[byte] |= high;
    if let Some(next) = bytes.get_mut(byte + 1) {
        *next |= low;
    }
}

fn symbol(c: char) -> Option<u8> {
    let c = match c.to_ascii_uppercase() {
        'O' => '0',
        'I' | 'L' => '1',
        c => c,
    };
    ALPHABET
        .iter()
        .position(|&a| char::from(a) == c)
        .and_then(|index| u8::try_from(index).ok())
}

#[cfg(test)]
mod tests {
    use super::{RECOVERY_KEY_CHARS, RecoveryKey, RecoveryKeyError, RecoverySlot};
    use crate::crypto::test_rng::{Broken, Counter};
    use crate::crypto::{CryptoError, RootKey};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn text_is_thirteen_groups_of_four() -> TestResult {
        let text = RecoveryKey::generate(&mut Counter::default())?.to_text();
        let groups: Vec<&str> = text.split('-').collect();
        assert_eq!(groups.len(), RECOVERY_KEY_CHARS / 4);
        assert!(groups.iter().all(|g| g.len() == 4));
        assert!(
            text.chars()
                .all(|c| c == '-' || "0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(c))
        );
        Ok(())
    }

    #[test]
    fn known_text_for_zero_key() -> TestResult {
        let key = RecoveryKey(crate::crypto::SymmetricKey::from_slice(&[0; 32])?);
        // SHA-256(0^32)의 첫 바이트는 0x66이다. 마지막 글자는 키의 마지막 비트 0과 검사 4비트 0110을 이은 6이다.
        assert_eq!(
            key.to_text().as_str(),
            "0000-0000-0000-0000-0000-0000-0000-0000-0000-0000-0000-0000-0006"
        );
        Ok(())
    }

    #[test]
    fn parses_what_it_prints_and_sloppy_input() -> TestResult {
        let key = RecoveryKey::generate(&mut Counter::default())?;
        let text = key.to_text();
        assert_eq!(RecoveryKey::parse(&text)?.0.expose(), key.0.expose());

        let sloppy: String = text
            .to_lowercase()
            .replace('-', " ")
            .replace('0', "o")
            .replace('1', "l");
        assert_eq!(RecoveryKey::parse(&sloppy)?.0.expose(), key.0.expose());

        let qr = key.to_qr_payload();
        assert!(qr.starts_with("VAULT-RECOVERY:"));
        assert_eq!(RecoveryKey::parse(&qr)?.0.expose(), key.0.expose());
        Ok(())
    }

    #[test]
    fn catches_typos_and_bad_length() -> TestResult {
        let text = RecoveryKey::generate(&mut Counter::default())?.to_text();
        let mut chars: Vec<char> = text.chars().collect();
        let mut caught = 0;
        for replacement in ['2', '3', '4', '5', '6', '7', '8', '9'] {
            if chars[0] == replacement {
                continue;
            }
            chars[0] = replacement;
            let typo: String = chars.iter().collect();
            if RecoveryKey::parse(&typo).err() == Some(RecoveryKeyError::Checksum) {
                caught += 1;
            }
        }
        assert!(caught >= 5);
        assert_eq!(
            RecoveryKey::parse(&text[..20]).err(),
            Some(RecoveryKeyError::Length)
        );
        assert_eq!(
            RecoveryKey::parse(&format!("{}0", text.as_str())).err(),
            Some(RecoveryKeyError::Length)
        );
        assert_eq!(
            RecoveryKey::parse(&text.replace('-', "U")).err(),
            Some(RecoveryKeyError::Character)
        );
        Ok(())
    }

    #[test]
    fn slot_returns_the_root_key() -> TestResult {
        let mut rng = Counter::default();
        let root = RootKey::generate(&mut rng)?;
        let recovery = RecoveryKey::generate(&mut rng)?;
        let slot = RecoverySlot::seal(&root, &recovery, "acct", &mut rng)?;
        assert_eq!(
            RecoverySlot::open(&recovery, "acct", &slot)?.expose(),
            root.expose()
        );

        let other = RecoveryKey::generate(&mut rng)?;
        assert!(matches!(
            RecoverySlot::open(&other, "acct", &slot),
            Err(CryptoError::Decrypt)
        ));
        assert!(matches!(
            RecoverySlot::open(&recovery, "other", &slot),
            Err(CryptoError::Decrypt)
        ));
        Ok(())
    }

    #[test]
    fn failures_and_formatting() -> TestResult {
        assert!(matches!(
            RecoveryKey::generate(&mut Broken),
            Err(CryptoError::Entropy)
        ));
        let key = RecoveryKey::generate(&mut Counter::default())?;
        assert_eq!(format!("{key:?}"), "RecoveryKey(***)");
        Ok(())
    }
}
