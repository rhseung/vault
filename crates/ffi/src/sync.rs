use rand_core::{TryCryptoRng, TryRng};
use vault_core::crypto::{AccountKeys, KeyBundle, RootKey, VaultKey};
use vault_core::model::{Device, Effect, Item, ItemId};
use vault_core::sync::receive::{ReceiveError, receive};
use vault_core::sync::record::{DeviceRecord, ItemRecord};
use vault_core::sync::remote_approval::ApprovalRecord;
use vault_core::sync::rotate::rotate_vault_key;

use crate::{Core, CoreError};

#[derive(Debug, Clone, uniffi::Record)]
pub struct SealedItem {
    pub id: String,
    pub schema: u32,
    pub key: Vec<u8>,
    pub content: Vec<u8>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SealedDevice {
    pub id: String,
    pub sealed: Vec<u8>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct Rotated {
    /// The new `KeyBundle` record. Save it before the item and device records.
    pub bundle: Vec<u8>,
    pub items: Vec<SealedItem>,
    pub devices: Vec<SealedDevice>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct Received {
    pub id: String,
    // 받은 판에 내 쪽 변경을 합쳤으면 다시 올려야 한다.
    pub needs_upload: bool,
}

#[uniffi::export]
impl Core {
    /// Makes a new account with one vault and returns the sealed key bundle to store in `CloudKit`.
    ///
    /// # Errors
    /// The root key is malformed or the OS has no randomness.
    pub fn create_account(&self, root_key: &[u8], account: &str) -> Result<Vec<u8>, CoreError> {
        let root = RootKey::from_slice(root_key).map_err(crypto)?;
        let mut rng = OsRng;
        let mut bundle = KeyBundle::new(AccountKeys::generate(&mut rng).map_err(crypto)?);
        let vault = self.vault_name()?;
        bundle
            .vaults
            .insert(vault, VaultKey::generate(&mut rng).map_err(crypto)?);
        let sealed = bundle.seal(&root, account, &mut rng).map_err(crypto)?;
        *self.keys.lock().map_err(|_| CoreError::Poisoned)? = Some(bundle);
        Ok(sealed)
    }

    /// # Errors
    /// The root key does not open this bundle.
    pub fn unlock(&self, root_key: &[u8], account: &str, bundle: &[u8]) -> Result<(), CoreError> {
        let root = RootKey::from_slice(root_key).map_err(crypto)?;
        let bundle = KeyBundle::open(&root, account, bundle).map_err(crypto)?;
        *self.keys.lock().map_err(|_| CoreError::Poisoned)? = Some(bundle);
        Ok(())
    }

    /// The unlocked key bundle in plain bytes, for the device copy that the Secure Enclave key wraps.
    ///
    /// # Errors
    /// Locked.
    pub fn device_copy(&self) -> Result<Vec<u8>, CoreError> {
        let keys = self.keys.lock().map_err(|_| CoreError::Poisoned)?;
        let bundle = keys.as_ref().ok_or(CoreError::Locked)?;
        Ok(bundle.to_device_copy().map_err(crypto)?.to_vec())
    }

    /// Unlocks with the device copy, without the root key.
    ///
    /// # Errors
    /// The bytes are not a key bundle.
    pub fn unlock_with_device_copy(&self, copy: &[u8]) -> Result<(), CoreError> {
        let bundle = KeyBundle::from_device_copy(copy).map_err(crypto)?;
        *self.keys.lock().map_err(|_| CoreError::Poisoned)? = Some(bundle);
        Ok(())
    }

    /// Forgets the keys and every decrypted item.
    ///
    /// # Errors
    /// A lock was poisoned.
    pub fn lock(&self) -> Result<(), CoreError> {
        *self.keys.lock().map_err(|_| CoreError::Poisoned)? = None;
        let mut state = self.state.lock().map_err(|_| CoreError::Poisoned)?;
        *state = vault_core::model::State::named(state.vault());
        Ok(())
    }

    #[must_use]
    pub fn is_unlocked(&self) -> bool {
        self.keys.lock().is_ok_and(|keys| keys.is_some())
    }

    /// Seals the current version of an item. Pass the item key of the record `CloudKit` already has, if any.
    ///
    /// # Errors
    /// Locked, unknown item, or the item is too large for one record.
    pub fn seal_item(&self, id: String, previous_key: Option<Vec<u8>>) -> Result<SealedItem, CoreError> {
        let state = self.state.lock().map_err(|_| CoreError::Poisoned)?;
        let item = state.record(&ItemId(id.clone())).ok_or(CoreError::NotFound)?;
        let previous = previous_key.map(|key| ItemRecord {
            id: item.id.clone(),
            schema: item.schema,
            key,
            content: Vec::new(),
        });
        self.with_vault_key(state.vault(), |vault, key| {
            // 금고 키를 교체하기 전에 받아 둔 레코드의 항목 키는 새 금고 키로 안 풀린다. 그때는 항목 키도 새로 만든다.
            let previous = previous.filter(|p| key.unwrap_item_key(vault, &p.id.0, &p.key).is_ok());
            ItemRecord::seal(vault, key, item, previous.as_ref(), &mut OsRng)
                .map_err(|e| CoreError::Op(e.to_string()))
        })
        .map(|record| SealedItem {
            id,
            schema: record.schema,
            key: record.key,
            content: record.content,
        })
    }

    /// Opens a record from `CloudKit` or the local cache and merges it into the state.
    ///
    /// # Errors
    /// Locked, or the record does not open with this vault key.
    pub fn receive_item(&self, record: SealedItem) -> Result<Received, CoreError> {
        let mut state = self.state.lock().map_err(|_| CoreError::Poisoned)?;
        let record = ItemRecord {
            id: ItemId(record.id),
            schema: record.schema,
            key: record.key,
            content: record.content,
        };
        let keys = self.keys.lock().map_err(|_| CoreError::Poisoned)?;
        let bundle = keys.as_ref().ok_or(CoreError::Locked)?;
        let mut clock = self.clock.lock().map_err(|_| CoreError::Poisoned)?;
        let needs_upload = receive(&mut state, bundle, &record, clock.as_mut()).map_err(|e| match e {
            ReceiveError::NoVaultKey(_) => CoreError::Locked,
            ReceiveError::Record(e) => CoreError::Op(e.to_string()),
        })?;
        let id = record.id.0;
        Ok(Received { id, needs_upload })
    }

    /// For a record deleted in `CloudKit` with no `Tombstone` to say when.
    ///
    /// # Errors
    /// A lock was poisoned.
    pub fn forget_item(&self, id: String) -> Result<(), CoreError> {
        self.receive_tombstone(id, 0)
    }

    /// Removes the item and remembers the deletion so that older edits from other devices stay deleted.
    ///
    /// # Errors
    /// A lock was poisoned.
    pub fn receive_tombstone(&self, id: String, deleted_ms: u64) -> Result<(), CoreError> {
        let mut state = self.state.lock().map_err(|_| CoreError::Poisoned)?;
        state.apply(&Effect::DeleteItem {
            id: ItemId(id),
            deleted_ms,
        });
        Ok(())
    }

    /// Drops tombstones older than 30 days. Returns their item ids so their `Tombstone` records can go too.
    ///
    /// # Errors
    /// A lock was poisoned.
    pub fn prune_tombstones(&self, now_ms: u64) -> Result<Vec<String>, CoreError> {
        let mut state = self.state.lock().map_err(|_| CoreError::Poisoned)?;
        let before: Vec<ItemId> = state.tombstones().map(|(id, _)| id.clone()).collect();
        state.prune_tombstones(now_ms);
        Ok(before
            .into_iter()
            .filter(|id| !state.is_tombstoned(id))
            .map(|id| id.0)
            .collect())
    }

    /// Makes a new vault key and new item keys, and reseals every item and device record.
    /// The keys in memory change only when everything sealed.
    ///
    /// Pass the same root key and account that unlocked the core.
    ///
    /// # Errors
    /// Locked, or an item is too large for one record.
    pub fn rotate_vault_key(
        &self,
        root_key: &[u8],
        account: &str,
        now_ms: u64,
    ) -> Result<Rotated, CoreError> {
        let root = RootKey::from_slice(root_key).map_err(crypto)?;
        let state = self.state.lock().map_err(|_| CoreError::Poisoned)?;
        let mut keys = self.keys.lock().map_err(|_| CoreError::Poisoned)?;
        let current = keys.as_ref().ok_or(CoreError::Locked)?;
        let mut next = current.clone();
        let rotation = rotate_vault_key(&state, &mut next, now_ms, &mut OsRng)
            .map_err(|e| CoreError::Op(e.to_string()))?;
        let bundle = next.seal(&root, account, &mut OsRng).map_err(crypto)?;
        *keys = Some(next);
        Ok(Rotated {
            bundle,
            items: rotation
                .items
                .into_iter()
                .map(|r| SealedItem {
                    id: r.id.0,
                    schema: r.schema,
                    key: r.key,
                    content: r.content,
                })
                .collect(),
            devices: rotation
                .devices
                .into_iter()
                .map(|r| SealedDevice {
                    id: r.id,
                    sealed: r.sealed,
                })
                .collect(),
        })
    }

    /// Seals a device record (`device-<id>`) with the vault key.
    ///
    /// # Errors
    /// Locked or unknown device.
    pub fn seal_device(&self, id: &str) -> Result<Vec<u8>, CoreError> {
        let state = self.state.lock().map_err(|_| CoreError::Poisoned)?;
        let device = state.device(id).ok_or(CoreError::NotFound)?;
        self.with_vault_key(state.vault(), |vault, key| {
            DeviceRecord::seal(vault, key, device, &mut OsRng).map_err(|e| CoreError::Op(e.to_string()))
        })
        .map(|record| record.sealed)
    }

    /// # Errors
    /// Locked, or the JSON is not an approval record from `daemon.remote-records`.
    pub fn seal_approval(&self, record_json: &str) -> Result<Vec<u8>, CoreError> {
        let record: ApprovalRecord = serde_json::from_str(record_json).map_err(|_| CoreError::InputJson)?;
        let state = self.state.lock().map_err(|_| CoreError::Poisoned)?;
        self.with_vault_key(state.vault(), |vault, key| {
            record
                .seal(vault, key, &mut OsRng)
                .map_err(|e| CoreError::Op(e.to_string()))
        })
    }

    /// # Errors
    /// Locked, or the record does not open with this vault key.
    pub fn open_approval(&self, id: &str, sealed: &[u8]) -> Result<String, CoreError> {
        let state = self.state.lock().map_err(|_| CoreError::Poisoned)?;
        let record = self.with_vault_key(state.vault(), |vault, key| {
            ApprovalRecord::open(vault, id, key, sealed).map_err(|e| CoreError::Op(e.to_string()))
        })?;
        serde_json::to_string(&record).map_err(|_| CoreError::Op("could not encode the record".into()))
    }

    /// # Errors
    /// Locked, or the record does not open with this vault key.
    pub fn receive_device(&self, id: String, sealed: Vec<u8>) -> Result<(), CoreError> {
        let mut state = self.state.lock().map_err(|_| CoreError::Poisoned)?;
        let record = DeviceRecord {
            id,
            layout: 1,
            sealed,
        };
        let device: Device = self.with_vault_key(state.vault(), |vault, key| {
            record.open(vault, key).map_err(|e| CoreError::Op(e.to_string()))
        })?;
        state.apply(&Effect::PutDevice(device));
        Ok(())
    }

    /// # Errors
    /// A lock was poisoned.
    pub fn forget_device(&self, id: String) -> Result<(), CoreError> {
        let mut state = self.state.lock().map_err(|_| CoreError::Poisoned)?;
        state.apply(&Effect::RemoveDevice { id });
        Ok(())
    }

    /// # Errors
    /// A lock was poisoned.
    pub fn item_ids(&self) -> Result<Vec<String>, CoreError> {
        let state = self.state.lock().map_err(|_| CoreError::Poisoned)?;
        Ok(state.records().map(|i: &Item| i.id.0.clone()).collect())
    }

    /// # Errors
    /// A lock was poisoned.
    pub fn vault_name(&self) -> Result<String, CoreError> {
        Ok(self
            .state
            .lock()
            .map_err(|_| CoreError::Poisoned)?
            .vault()
            .to_owned())
    }
}

impl Core {
    fn with_vault_key<T>(
        &self,
        vault: &str,
        f: impl FnOnce(&str, &VaultKey) -> Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        let keys = self.keys.lock().map_err(|_| CoreError::Poisoned)?;
        let bundle = keys.as_ref().ok_or(CoreError::Locked)?;
        let key = bundle.vaults.get(vault).ok_or(CoreError::Locked)?;
        f(vault, key)
    }
}

#[allow(clippy::needless_pass_by_value)]
pub(crate) fn crypto(error: vault_core::crypto::CryptoError) -> CoreError {
    CoreError::Op(error.to_string())
}

pub(crate) struct OsRng;

impl TryRng for OsRng {
    type Error = getrandom::Error;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        let mut bytes = [0; 4];
        self.try_fill_bytes(&mut bytes)?;
        Ok(u32::from_le_bytes(bytes))
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        let mut bytes = [0; 8];
        self.try_fill_bytes(&mut bytes)?;
        Ok(u64::from_le_bytes(bytes))
    }

    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Self::Error> {
        getrandom::fill(dst)
    }
}

impl TryCryptoRng for OsRng {}

#[cfg(test)]
mod tests {
    use crate::{CallerInfo, Core, CoreError, EnvInfo};

    const ROOT: [u8; 32] = [9; 32];
    const ID: &str = "07070707070707070707070707070707";

    fn env(device: &str, now_ms: u64) -> EnvInfo {
        EnvInfo {
            now_ms,
            device: device.into(),
            seed: vec![7; 16],
            caller: CallerInfo::Human,
            approved: false,
        }
    }

    fn edit(core: &Core, device: &str, now_ms: u64, input: &str) -> Result<(), CoreError> {
        core.run("item.edit-field".into(), input, env(device, now_ms))
            .map(drop)
    }

    #[test]
    fn a_second_device_opens_and_merges_records() -> Result<(), CoreError> {
        let mac = Core::new();
        let bundle = mac.create_account(&ROOT, "acct")?;
        mac.run(
            "item.create".into(),
            r#"{"type":"login","title":"GitHub","fields":{"password":"one","username":"octo"}}"#,
            env("mac", 1),
        )?;
        let first = mac.seal_item(ID.into(), None)?;

        let phone = Core::new();
        assert!(matches!(
            phone.receive_item(first.clone()),
            Err(CoreError::Locked)
        ));
        phone.unlock(&ROOT, "acct", &bundle)?;
        assert!(!phone.receive_item(first.clone())?.needs_upload);

        edit(
            &mac,
            "mac",
            10,
            &format!(r#"{{"item":"{ID}","field":"password","value":"two"}}"#),
        )?;
        edit(
            &phone,
            "phone",
            11,
            &format!(r#"{{"item":"{ID}","field":"username","value":"cat"}}"#),
        )?;
        let from_mac = mac.seal_item(ID.into(), Some(first.key.clone()))?;
        assert_eq!(from_mac.key, first.key);
        assert!(phone.receive_item(from_mac)?.needs_upload);
        let shown = phone.run(
            "item.get".into(),
            &format!(r#"{{"id":"{ID}"}}"#),
            env("phone", 12),
        )?;
        assert!(shown.output_json.contains("cat"));

        phone.lock()?;
        assert!(!phone.is_unlocked());
        assert_eq!(phone.item_ids()?.len(), 0);
        Ok(())
    }

    #[test]
    fn a_wrong_root_key_does_not_unlock() -> Result<(), CoreError> {
        let bundle = Core::new().create_account(&ROOT, "acct")?;
        assert!(Core::new().unlock(&[1; 32], "acct", &bundle).is_err());
        Ok(())
    }

    #[test]
    fn the_device_copy_unlocks_without_the_root_key() -> Result<(), CoreError> {
        let mac = Core::new();
        mac.create_account(&ROOT, "acct")?;
        mac.run(
            "item.create".into(),
            r#"{"type":"login","title":"GitHub","fields":{"password":"one"}}"#,
            env("mac", 1),
        )?;
        let sealed = mac.seal_item(ID.into(), None)?;
        let copy = mac.device_copy()?;
        mac.lock()?;
        assert!(matches!(mac.device_copy(), Err(CoreError::Locked)));

        mac.unlock_with_device_copy(&copy)?;
        mac.receive_item(sealed)?;
        assert!(mac.is_unlocked());
        assert!(Core::new().unlock_with_device_copy(&[1, 2, 3]).is_err());
        Ok(())
    }
}
