use vault_core::crypto::{RecoveryKey, RecoveryKeyError, RecoverySlot, RootKey};

use crate::CoreError;
use crate::sync::{OsRng, crypto};

#[derive(Debug, Clone, uniffi::Record)]
pub struct RecoveryKit {
    /// 52 characters in groups of four, for the printed kit.
    pub text: String,
    pub qr_payload: String,
    /// The `RecoverySlot` record. Saving it makes every older kit useless.
    pub slot: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RecoveryKeyCheck {
    Valid,
    Length,
    Character,
    Typo,
}

/// Makes a new recovery key and seals the root key with it.
///
/// # Errors
/// The root key is malformed or the OS has no randomness.
#[uniffi::export]
pub fn new_recovery_kit(root_key: &[u8], account: &str) -> Result<RecoveryKit, CoreError> {
    let root = RootKey::from_slice(root_key).map_err(crypto)?;
    let mut rng = OsRng;
    let recovery = RecoveryKey::generate(&mut rng).map_err(crypto)?;
    let slot = RecoverySlot::seal(&root, &recovery, account, &mut rng).map_err(crypto)?;
    Ok(RecoveryKit {
        text: recovery.to_text().to_string(),
        qr_payload: recovery.to_qr_payload().to_string(),
        slot,
    })
}

/// Checks a typed or scanned recovery key as the person enters it.
#[uniffi::export]
#[must_use]
pub fn check_recovery_key(text: &str) -> RecoveryKeyCheck {
    match RecoveryKey::parse(text) {
        Ok(_) => RecoveryKeyCheck::Valid,
        Err(RecoveryKeyError::Length) => RecoveryKeyCheck::Length,
        Err(RecoveryKeyError::Character) => RecoveryKeyCheck::Character,
        Err(RecoveryKeyError::Checksum) => RecoveryKeyCheck::Typo,
    }
}

/// Opens the `RecoverySlot` with a typed key or a scanned QR and returns the root key to put back in the keychain.
///
/// # Errors
/// The key is malformed, or it is not the key this slot was sealed with.
#[uniffi::export]
pub fn open_recovery_slot(text: &str, account: &str, slot: &[u8]) -> Result<Vec<u8>, CoreError> {
    let recovery = RecoveryKey::parse(text).map_err(|e| CoreError::Op(e.to_string()))?;
    let root = RecoverySlot::open(&recovery, account, slot).map_err(crypto)?;
    Ok(root.expose().to_vec())
}

#[cfg(test)]
mod tests {
    use super::{RecoveryKeyCheck, check_recovery_key, new_recovery_kit, open_recovery_slot};
    use crate::CoreError;

    #[test]
    fn a_new_kit_opens_its_slot_and_old_kits_stop_working() -> Result<(), CoreError> {
        let root = [7u8; 32];
        let first = new_recovery_kit(&root, "acct")?;
        assert_eq!(check_recovery_key(&first.text), RecoveryKeyCheck::Valid);
        assert_eq!(open_recovery_slot(&first.qr_payload, "acct", &first.slot)?, root);
        let second = new_recovery_kit(&root, "acct")?;
        assert!(open_recovery_slot(&first.text, "acct", &second.slot).is_err());
        assert!(open_recovery_slot(&second.text, "other", &second.slot).is_err());

        let mut typo = second.text.clone();
        let last = typo.pop().map_or('0', |c| if c == '0' { '1' } else { '0' });
        typo.push(last);
        assert_ne!(check_recovery_key(&typo), RecoveryKeyCheck::Valid);
        assert_eq!(check_recovery_key("ABCD"), RecoveryKeyCheck::Length);
        Ok(())
    }
}
