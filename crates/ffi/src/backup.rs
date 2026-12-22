use vault_core::crypto::{RecoveryKey, RootKey};
use vault_core::sync::backup::{Backup, BackupError};

use crate::sync::{OsRng, crypto};
use crate::{Core, CoreError};

#[derive(Debug, Clone, uniffi::Record)]
pub struct BackupSummary {
    pub account: String,
    pub vault: String,
    pub created_ms: u64,
    pub items: u64,
    pub has_recovery_slot: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct RestoredBackup {
    /// Every restored record, to upload so `CloudKit` holds them again.
    pub ids: Vec<String>,
    pub sealed_bundle: Vec<u8>,
}

#[allow(clippy::needless_pass_by_value)]
fn backup(error: BackupError) -> CoreError {
    CoreError::Op(error.to_string())
}

#[uniffi::export]
impl Core {
    /// Writes the encrypted backup file: the sealed `KeyBundle`, the recovery slot and every record, all as ciphertext.
    ///
    /// # Errors
    /// Locked, or an item is too large for one record.
    #[allow(clippy::needless_pass_by_value)]
    pub fn export_backup(
        &self,
        root_key: &[u8],
        account: &str,
        recovery_slot: Option<Vec<u8>>,
        now_ms: u64,
    ) -> Result<Vec<u8>, CoreError> {
        let root = RootKey::from_slice(root_key).map_err(crypto)?;
        let state = self.state.lock().map_err(|_| CoreError::Poisoned)?;
        let keys = self.keys.lock().map_err(|_| CoreError::Poisoned)?;
        let bundle = keys.as_ref().ok_or(CoreError::Locked)?;
        Backup::write(
            &state,
            bundle,
            &root,
            account,
            recovery_slot.as_deref(),
            now_ms,
            &mut OsRng,
        )
        .map_err(backup)
    }

    /// Replaces the keys and every item with the backup's. Upload the items afterwards to refill `CloudKit`.
    ///
    /// # Errors
    /// The root key does not open this backup, or the file was altered.
    pub fn restore_backup(&self, bytes: &[u8], root_key: &[u8]) -> Result<RestoredBackup, CoreError> {
        let root = RootKey::from_slice(root_key).map_err(crypto)?;
        let restored = Backup::restore(bytes, &root).map_err(backup)?;
        let ids = restored.state.records().map(|item| item.id.0.clone()).collect();
        *self.state.lock().map_err(|_| CoreError::Poisoned)? = restored.state;
        *self.keys.lock().map_err(|_| CoreError::Poisoned)? = Some(restored.bundle);
        Ok(RestoredBackup {
            ids,
            sealed_bundle: restored.sealed_bundle,
        })
    }
}

/// # Errors
/// The bytes are not a Vault backup file.
#[uniffi::export]
pub fn inspect_backup(bytes: &[u8]) -> Result<BackupSummary, CoreError> {
    let info = Backup::inspect(bytes).map_err(backup)?;
    Ok(BackupSummary {
        account: info.account,
        vault: info.vault,
        created_ms: info.created_ms,
        items: info.items as u64,
        has_recovery_slot: info.has_recovery_slot,
    })
}

/// Gets the root key back from a backup with the printed recovery key.
///
/// # Errors
/// The backup has no recovery slot, or the key is wrong.
#[uniffi::export]
pub fn backup_root_from_recovery(bytes: &[u8], recovery_key: &str) -> Result<Vec<u8>, CoreError> {
    let recovery = RecoveryKey::parse(recovery_key).map_err(|e| CoreError::Op(e.to_string()))?;
    let root = Backup::recover_root(bytes, &recovery).map_err(backup)?;
    Ok(root.expose().to_vec())
}

#[cfg(test)]
mod tests {
    use super::{backup_root_from_recovery, inspect_backup};
    use crate::recovery::new_recovery_kit;
    use crate::{Core, CoreError};

    #[test]
    fn backup_round_trips_through_the_ffi() -> Result<(), CoreError> {
        let root = [5u8; 32];
        let mac = Core::new();
        mac.create_account(&root, "acct")?;
        let kit = new_recovery_kit(&root, "acct")?;
        let bytes = mac.export_backup(&root, "acct", Some(kit.slot), 1)?;
        let summary = inspect_backup(&bytes)?;
        assert!(summary.has_recovery_slot);
        assert_eq!(backup_root_from_recovery(&bytes, &kit.text)?, root);

        let fresh = Core::new();
        assert!(fresh.restore_backup(&bytes, &[6u8; 32]).is_err());
        let restored = fresh.restore_backup(&bytes, &root)?;
        assert!(fresh.is_unlocked());
        fresh.unlock(&root, "acct", &restored.sealed_bundle)?;
        Ok(())
    }
}
