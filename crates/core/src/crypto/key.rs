use std::fmt;

use rand_core::TryCryptoRng;
use zeroize::{Zeroize, ZeroizeOnDrop};

use super::CryptoError;

pub const KEY_LEN: usize = 32;

#[derive(Clone)]
pub struct SymmetricKey([u8; KEY_LEN]);

impl SymmetricKey {
    // core는 OS 난수를 직접 부르지 않는다. 해석기가 getrandom 같은 원천을 넘긴다.
    pub fn generate<R: TryCryptoRng + ?Sized>(rng: &mut R) -> Result<Self, CryptoError> {
        let mut key = Self([0; KEY_LEN]);
        rng.try_fill_bytes(&mut key.0).map_err(|_| CryptoError::Entropy)?;
        Ok(key)
    }

    pub fn from_slice(bytes: &[u8]) -> Result<Self, CryptoError> {
        let mut key = Self([0; KEY_LEN]);
        if bytes.len() != KEY_LEN {
            return Err(CryptoError::KeyLength { expected: KEY_LEN });
        }
        key.0.copy_from_slice(bytes);
        Ok(key)
    }

    pub fn expose(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

impl Drop for SymmetricKey {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl ZeroizeOnDrop for SymmetricKey {}

impl fmt::Debug for SymmetricKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SymmetricKey(***)")
    }
}

impl fmt::Display for SymmetricKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("***")
    }
}

#[cfg(test)]
mod tests {
    use super::{CryptoError, KEY_LEN, SymmetricKey};
    use crate::crypto::test_rng::{Broken, Counter};

    #[test]
    fn formatting_hides_the_key() -> Result<(), CryptoError> {
        let key = SymmetricKey::generate(&mut Counter::default())?;
        assert_eq!(format!("{key:?}"), "SymmetricKey(***)");
        assert_eq!(format!("{key}"), "***");
        Ok(())
    }

    #[test]
    fn generate_reports_a_broken_source() {
        assert_eq!(
            SymmetricKey::generate(&mut Broken).err(),
            Some(CryptoError::Entropy)
        );
    }

    #[test]
    fn from_slice_rejects_other_lengths() {
        assert_eq!(
            SymmetricKey::from_slice(&[0; 16]).err(),
            Some(CryptoError::KeyLength { expected: KEY_LEN })
        );
    }
}
