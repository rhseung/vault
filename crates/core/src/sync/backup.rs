use rand_core::TryCryptoRng;
use serde::{Deserialize, Serialize};

use crate::crypto::{CryptoError, KeyBundle, RecoveryKey, RecoverySlot, RootKey};
use crate::model::{Effect, ItemId, State};
use crate::sync::record::{DeviceRecord, ItemRecord, RecordError};

const FORMAT: &str = "vault-backup";
const VERSION: u32 = 1;

// Apple 계정을 잃었을 때를 위한 파일. CloudKit에 올리는 것과 같은 암호문만 담는다.
// 루트 키로 KeyBundle을 열거나, 복구 키로 RecoverySlot을 열어 루트 키를 얻는다.
#[derive(Debug, Serialize, Deserialize)]
struct File {
    format: String,
    version: u32,
    account: String,
    vault: String,
    created_ms: u64,
    #[serde(with = "b64")]
    bundle: Vec<u8>,
    #[serde(default, with = "b64_opt", skip_serializing_if = "Option::is_none")]
    recovery_slot: Option<Vec<u8>>,
    items: Vec<ItemEntry>,
    #[serde(default)]
    devices: Vec<DeviceEntry>,
    #[serde(default)]
    tombstones: Vec<(String, u64)>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ItemEntry {
    id: String,
    schema: u32,
    #[serde(with = "b64")]
    key: Vec<u8>,
    #[serde(with = "b64")]
    content: Vec<u8>,
}

#[derive(Debug, Serialize, Deserialize)]
struct DeviceEntry {
    id: String,
    layout: u8,
    #[serde(with = "b64")]
    sealed: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupInfo {
    pub account: String,
    pub vault: String,
    pub created_ms: u64,
    pub items: usize,
    pub has_recovery_slot: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum BackupError {
    #[error("not a Vault backup file")]
    Format,
    #[error("this backup was made by a newer Vault")]
    Version,
    #[error("this backup has no recovery slot; open it with the root key")]
    NoRecoverySlot,
    #[error("this account has no key for vault `{0}`")]
    NoVaultKey(String),
    #[error(transparent)]
    Crypto(#[from] CryptoError),
    #[error(transparent)]
    Record(#[from] RecordError),
}

pub struct Restored {
    pub bundle: KeyBundle,
    /// The bundle as the backup holds it, sealed with the root key, to put back in `CloudKit`.
    pub sealed_bundle: Vec<u8>,
    pub state: State,
}

impl std::fmt::Debug for Restored {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Restored").finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub struct Backup;

impl Backup {
    /// # Errors
    /// The vault has no key, the random source fails, or an item is too large for one record.
    pub fn write<R: TryCryptoRng + ?Sized>(
        state: &State,
        bundle: &KeyBundle,
        root: &RootKey,
        account: &str,
        recovery_slot: Option<&[u8]>,
        now_ms: u64,
        rng: &mut R,
    ) -> Result<Vec<u8>, BackupError> {
        let vault = state.vault();
        let key = bundle
            .vaults
            .get(vault)
            .ok_or_else(|| BackupError::NoVaultKey(vault.to_owned()))?;
        let mut items = Vec::new();
        for item in state.records() {
            let record = ItemRecord::seal(vault, key, item, None, rng)?;
            items.push(ItemEntry {
                id: record.id.0,
                schema: record.schema,
                key: record.key,
                content: record.content,
            });
        }
        let mut devices = Vec::new();
        for device in state.devices() {
            let record = DeviceRecord::seal(vault, key, device, rng)?;
            devices.push(DeviceEntry {
                id: record.id,
                layout: record.layout,
                sealed: record.sealed,
            });
        }
        let file = File {
            format: FORMAT.into(),
            version: VERSION,
            account: account.into(),
            vault: vault.into(),
            created_ms: now_ms,
            bundle: bundle.seal(root, account, rng)?,
            recovery_slot: recovery_slot.map(<[u8]>::to_vec),
            items,
            devices,
            tombstones: state.tombstones().map(|(id, at)| (id.0.clone(), at)).collect(),
        };
        serde_json::to_vec(&file).map_err(|_| BackupError::Format)
    }

    /// # Errors
    /// The bytes are not a backup file.
    pub fn inspect(bytes: &[u8]) -> Result<BackupInfo, BackupError> {
        let file = parse(bytes)?;
        Ok(BackupInfo {
            account: file.account,
            vault: file.vault,
            created_ms: file.created_ms,
            items: file.items.len(),
            has_recovery_slot: file.recovery_slot.is_some(),
        })
    }

    /// # Errors
    /// The root key does not open this backup, or a record inside was altered.
    pub fn restore(bytes: &[u8], root: &RootKey) -> Result<Restored, BackupError> {
        let file = parse(bytes)?;
        let bundle = KeyBundle::open(root, &file.account, &file.bundle)?;
        let mut state = State::named(file.vault.clone());
        for (id, at) in &file.tombstones {
            state.apply(&Effect::DeleteItem {
                id: ItemId(id.clone()),
                deleted_ms: *at,
            });
        }
        let vault = file.vault.as_str();
        for entry in file.items {
            let record = ItemRecord {
                id: ItemId(entry.id),
                schema: entry.schema,
                key: entry.key,
                content: entry.content,
            };
            let item = bundle
                .vault_keys(vault)
                .find_map(|key| record.open(vault, key).ok())
                .ok_or(BackupError::Crypto(CryptoError::Decrypt))?;
            state.apply(&Effect::PutItem(Box::new(item)));
        }
        for entry in file.devices {
            let record = DeviceRecord {
                id: entry.id,
                layout: entry.layout,
                sealed: entry.sealed,
            };
            let device = bundle
                .vault_keys(vault)
                .find_map(|key| record.open(vault, key).ok())
                .ok_or(BackupError::Crypto(CryptoError::Decrypt))?;
            state.apply(&Effect::PutDevice(device));
        }
        Ok(Restored {
            bundle,
            sealed_bundle: file.bundle,
            state,
        })
    }

    /// Opens the backup's recovery slot and returns the root key, for when the keychain copy is gone.
    ///
    /// # Errors
    /// The backup has no slot, or the recovery key is not the one the slot was sealed with.
    pub fn recover_root(bytes: &[u8], recovery: &RecoveryKey) -> Result<RootKey, BackupError> {
        let file = parse(bytes)?;
        let slot = file.recovery_slot.ok_or(BackupError::NoRecoverySlot)?;
        Ok(RecoverySlot::open(recovery, &file.account, &slot)?)
    }
}

fn parse(bytes: &[u8]) -> Result<File, BackupError> {
    let file: File = serde_json::from_slice(bytes).map_err(|_| BackupError::Format)?;
    if file.format != FORMAT {
        return Err(BackupError::Format);
    }
    if file.version > VERSION {
        return Err(BackupError::Version);
    }
    Ok(file)
}

mod b64 {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
        STANDARD
            .decode(String::deserialize(deserializer)?)
            .map_err(serde::de::Error::custom)
    }
}

mod b64_opt {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use serde::{Deserialize, Deserializer, Serializer};

    #[allow(clippy::ref_option)]
    pub fn serialize<S: Serializer>(bytes: &Option<Vec<u8>>, serializer: S) -> Result<S::Ok, S::Error> {
        match bytes {
            Some(bytes) => serializer.serialize_str(&STANDARD.encode(bytes)),
            None => serializer.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Vec<u8>>, D::Error> {
        Option::<String>::deserialize(deserializer)?
            .map(|text| STANDARD.decode(text).map_err(serde::de::Error::custom))
            .transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::{Backup, BackupError};
    use crate::crypto::test_rng::Counter;
    use crate::crypto::{AccountKeys, KeyBundle, RecoveryKey, RecoverySlot, RootKey, VaultKey};
    use crate::model::{Device, DeviceKind, Effect, Field, Item, ItemId, State};

    #[test]
    fn backup_restores_with_the_root_key_or_the_recovery_key() -> Result<(), Box<dyn std::error::Error>> {
        let mut rng = Counter::default();
        let root = RootKey::generate(&mut rng)?;
        let mut bundle = KeyBundle::new(AccountKeys::generate(&mut rng)?);
        bundle
            .vaults
            .insert("personal".into(), VaultKey::generate(&mut rng)?);
        let mut state = State::default();
        let mut item = Item::new(ItemId("i".into()), "login", "GitHub", 1);
        item.fields.insert("password".into(), Field::new("hunter2"));
        state.apply(&Effect::PutItem(Box::new(item.clone())));
        state.apply(&Effect::DeleteItem {
            id: ItemId("gone".into()),
            deleted_ms: 3,
        });
        state.apply(&Effect::PutDevice(Device {
            id: "mac".into(),
            name: "MacBook".into(),
            kind: DeviceKind::Mac,
            signing_key: Vec::new(),
            added_ms: 1,
            seen_ms: 2,
        }));
        let recovery = RecoveryKey::generate(&mut rng)?;
        let slot = RecoverySlot::seal(&root, &recovery, "acct", &mut rng)?;

        let bytes = Backup::write(&state, &bundle, &root, "acct", Some(&slot), 9, &mut rng)?;
        let text = String::from_utf8(bytes.clone())?;
        assert!(!text.contains("hunter2") && !text.contains("GitHub") && !text.contains("MacBook"));
        let info = Backup::inspect(&bytes)?;
        assert_eq!(
            (info.account.as_str(), info.items, info.has_recovery_slot),
            ("acct", 1, true)
        );

        let restored = Backup::restore(&bytes, &root)?;
        assert_eq!(restored.state.item(&item.id), Some(&item));
        assert!(restored.state.is_tombstoned(&ItemId("gone".into())));
        assert!(restored.state.device("mac").is_some());

        let recovered = Backup::recover_root(&bytes, &recovery)?;
        assert_eq!(recovered.expose(), root.expose());
        let other = RootKey::generate(&mut rng)?;
        assert!(Backup::restore(&bytes, &other).is_err());
        assert!(matches!(Backup::inspect(b"{}"), Err(BackupError::Format)));
        Ok(())
    }
}
