use rand_core::TryCryptoRng;

use crate::crypto::{CryptoError, ItemKey, VaultKey};
use crate::model::{Device, Item, ItemCodecError, ItemId};

// CloudKit 레코드는 자산을 빼고 1 MB까지다. 시스템 필드와 키 필드 몫을 남겨 항목 내용은 이보다 작아야 한다.
pub const MAX_RECORD_BYTES: usize = 1_000_000;
pub const MAX_ITEM_CONTENT_BYTES: usize = 900_000;

pub const ZONE_PREFIX: &str = "vault-";
// 비상 연락인 하나 = 이 접두사의 존 하나. 금고 존과 섞이지 않게 접두사를 따로 둔다.
pub const EMERGENCY_ZONE_PREFIX: &str = "emergency-";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldType {
    Bytes,
    Int,
    Asset,
    Reference,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordField {
    pub name: &'static str,
    pub field_type: FieldType,
}

const fn field(name: &'static str, field_type: FieldType) -> RecordField {
    RecordField { name, field_type }
}

// 레코드 이름은 무작위 ID라 CloudKit은 종류, 크기, 시각만 본다. 평문으로 두는 것은 스키마 판, 공개키, 묘비 시각뿐이다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordType {
    KeyBundle,
    RecoverySlot,
    Account,
    Item,
    Attachment,
    Device,
    Approval,
    Tombstone,
    ShareKey,
    Member,
    VaultInfo,
    EmergencyGrant,
    EmergencyRequest,
    EmergencyDenial,
    EmergencyRelease,
    ShareLink,
}

impl RecordType {
    pub const ALL: [Self; 16] = [
        Self::KeyBundle,
        Self::RecoverySlot,
        Self::Account,
        Self::Item,
        Self::Attachment,
        Self::Device,
        Self::Approval,
        Self::Tombstone,
        Self::ShareKey,
        Self::Member,
        Self::VaultInfo,
        Self::EmergencyGrant,
        Self::EmergencyRequest,
        Self::EmergencyDenial,
        Self::EmergencyRelease,
        Self::ShareLink,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::KeyBundle => "KeyBundle",
            Self::RecoverySlot => "RecoverySlot",
            Self::Account => "Account",
            Self::Item => "Item",
            Self::Attachment => "Attachment",
            Self::Device => "Device",
            Self::Approval => "Approval",
            Self::Tombstone => "Tombstone",
            Self::ShareKey => "ShareKey",
            Self::Member => "Member",
            Self::VaultInfo => "VaultInfo",
            Self::EmergencyGrant => "EmergencyGrant",
            Self::EmergencyRequest => "EmergencyRequest",
            Self::EmergencyDenial => "EmergencyDenial",
            Self::EmergencyRelease => "EmergencyRelease",
            Self::ShareLink => "ShareLink",
        }
    }

    pub fn fields(self) -> &'static [RecordField] {
        match self {
            Self::KeyBundle | Self::RecoverySlot | Self::Device | Self::VaultInfo => SEALED,
            Self::Approval => APPROVAL,
            Self::Account | Self::Member => ACCOUNT,
            Self::ShareKey => SHARE_KEY,
            Self::Item => ITEM,
            Self::Attachment => ATTACHMENT,
            Self::Tombstone => TOMBSTONE,
            Self::EmergencyGrant => EMERGENCY_GRANT,
            Self::EmergencyRequest => EMERGENCY_REQUEST,
            Self::EmergencyDenial => EMERGENCY_DENIAL,
            Self::EmergencyRelease => EMERGENCY_RELEASE,
            Self::ShareLink => SHARE_LINK,
        }
    }
}

// 비상 접근 레코드는 공개키, 시각, 서명뿐이라 평문으로 둔다. 금고 키는 내줄 때 ShareKey로 따로 봉인한다.
const EMERGENCY_GRANT: &[RecordField] = &[
    field("ownerExchangeKey", FieldType::Bytes),
    field("ownerSigningKey", FieldType::Bytes),
    field("contactExchangeKey", FieldType::Bytes),
    field("contactSigningKey", FieldType::Bytes),
    field("waitHours", FieldType::Int),
];
const EMERGENCY_REQUEST: &[RecordField] = &[
    field("requestedAt", FieldType::Int),
    field("signature", FieldType::Bytes),
];
const EMERGENCY_DENIAL: &[RecordField] = &[
    field("deniedAt", FieldType::Int),
    field("signature", FieldType::Bytes),
];
const EMERGENCY_RELEASE: &[RecordField] = &[
    field("releasedAt", FieldType::Int),
    field("shareURL", FieldType::Bytes),
];
// 공개 DB에 올리는 링크 암호문. 키는 링크에만 있다.
const SHARE_LINK: &[RecordField] = &[
    field("sealed", FieldType::Bytes),
    field("expiresAt", FieldType::Int),
];
const SEALED: &[RecordField] = &[field("layout", FieldType::Int), field("sealed", FieldType::Bytes)];
// 맥이 봉인한 요청을 올리고, 아이폰·워치가 같은 레코드의 answer에 기기 키로 서명한 답(JSON)을 쓴다.
const APPROVAL: &[RecordField] = &[
    field("layout", FieldType::Int),
    field("sealed", FieldType::Bytes),
    field("answer", FieldType::Bytes),
];
const ACCOUNT: &[RecordField] = &[
    field("exchangeKey", FieldType::Bytes),
    field("signingKey", FieldType::Bytes),
];
// 공유 금고 존에 받는 사람마다 하나. 보낸 사람 공개키는 평문으로 두고, 받는 쪽은 지문을 확인한 키와 같을 때만 연다.
const SHARE_KEY: &[RecordField] = &[
    field("layout", FieldType::Int),
    field("sealed", FieldType::Bytes),
    field("fromExchangeKey", FieldType::Bytes),
    field("fromSigningKey", FieldType::Bytes),
];
const ITEM: &[RecordField] = &[
    field("schema", FieldType::Int),
    field("key", FieldType::Bytes),
    field("content", FieldType::Bytes),
];
const ATTACHMENT: &[RecordField] = &[
    field("item", FieldType::Reference),
    field("content", FieldType::Asset),
];
const TOMBSTONE: &[RecordField] = &[field("deletedAt", FieldType::Int)];

pub fn zone_name(vault: &str) -> String {
    format!("{ZONE_PREFIX}{vault}")
}

#[derive(Debug, thiserror::Error)]
pub enum RecordError {
    #[error(transparent)]
    Crypto(#[from] CryptoError),
    #[error(transparent)]
    Codec(#[from] ItemCodecError),
    #[error("item content is {bytes} bytes; move large values to attachments")]
    TooLarge { bytes: usize },
    #[error("record does not belong to this item")]
    Mismatch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemRecord {
    pub id: ItemId,
    pub schema: u32,
    pub key: Vec<u8>,
    pub content: Vec<u8>,
}

impl ItemRecord {
    // 고칠 때는 이전 레코드의 항목 키를 다시 쓴다. 첨부파일 키가 항목 키에서 나오므로 키가 바뀌면 첨부를 못 연다.
    pub fn seal<R: TryCryptoRng + ?Sized>(
        vault: &str,
        vault_key: &VaultKey,
        item: &Item,
        previous: Option<&Self>,
        rng: &mut R,
    ) -> Result<Self, RecordError> {
        let id = item.id.0.as_str();
        let (key, wrapped) = match previous {
            Some(previous) if previous.id == item.id => (
                vault_key.unwrap_item_key(vault, id, &previous.key)?,
                previous.key.clone(),
            ),
            Some(_) => return Err(RecordError::Mismatch),
            None => {
                let key = ItemKey::generate(rng)?;
                let wrapped = vault_key.wrap_item_key(vault, id, &key, rng)?;
                (key, wrapped)
            }
        };
        let plaintext = item.to_cbor()?;
        if plaintext.len() > MAX_ITEM_CONTENT_BYTES {
            return Err(RecordError::TooLarge {
                bytes: plaintext.len(),
            });
        }
        Ok(Self {
            id: item.id.clone(),
            schema: item.schema,
            key: wrapped,
            content: key.seal_content(vault, id, &plaintext, rng)?,
        })
    }

    pub fn open(&self, vault: &str, vault_key: &VaultKey) -> Result<Item, RecordError> {
        let id = self.id.0.as_str();
        let key = vault_key.unwrap_item_key(vault, id, &self.key)?;
        let item = Item::from_cbor(&key.open_content(vault, id, &self.content)?)?;
        if item.id != self.id {
            return Err(RecordError::Mismatch);
        }
        Ok(item)
    }
}

pub const DEVICE_PREFIX: &str = "device-";
pub const TOMBSTONE_PREFIX: &str = "tomb-";
const DEVICE_LAYOUT: u8 = 1;

// Device 레코드: 이름이 `device-<기기 ID>`, 필드 `layout`과 `sealed`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceRecord {
    pub id: String,
    pub layout: u8,
    pub sealed: Vec<u8>,
}

impl DeviceRecord {
    pub fn seal<R: TryCryptoRng + ?Sized>(
        vault: &str,
        vault_key: &VaultKey,
        device: &Device,
        rng: &mut R,
    ) -> Result<Self, RecordError> {
        let plaintext = serde_json::to_vec(device).map_err(|_| ItemCodecError::Encode)?;
        Ok(Self {
            id: device.id.clone(),
            layout: DEVICE_LAYOUT,
            sealed: vault_key.seal_device(vault, &device.id, &plaintext, rng)?,
        })
    }

    pub fn open(&self, vault: &str, vault_key: &VaultKey) -> Result<Device, RecordError> {
        let plaintext = vault_key.open_device(vault, &self.id, &self.sealed)?;
        let device: Device = serde_json::from_slice(&plaintext).map_err(|_| ItemCodecError::Decode)?;
        if device.id != self.id {
            return Err(RecordError::Mismatch);
        }
        Ok(device)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tombstone {
    pub item: ItemId,
    pub deleted_ms: u64,
}

#[cfg(test)]
mod tests {
    use super::{ItemRecord, MAX_ITEM_CONTENT_BYTES, RecordError, RecordType, zone_name};
    use crate::crypto::VaultKey;
    use crate::crypto::test_rng::Counter;
    use crate::model::{Field, Item, ItemId};

    fn item() -> Item {
        let mut item = Item::new(ItemId("item-1".into()), "login", "GitHub", 1);
        item.fields.insert("password".into(), Field::new("hunter2"));
        item
    }

    #[test]
    fn seals_and_opens_a_device() -> Result<(), RecordError> {
        use super::DeviceRecord;
        use crate::model::{Device, DeviceKind};

        let mut rng = Counter::default();
        let key = VaultKey::generate(&mut rng)?;
        let device = Device {
            id: "d1".into(),
            name: "MacBook Pro".into(),
            kind: DeviceKind::Mac,
            signing_key: vec![1, 2, 3],
            added_ms: 1,
            seen_ms: 2,
        };
        let record = DeviceRecord::seal("v1", &key, &device, &mut rng)?;
        assert!(!record.sealed.windows(7).any(|w| w == b"MacBook"));
        assert_eq!(record.open("v1", &key)?, device);
        let moved = DeviceRecord {
            id: "d2".into(),
            ..record
        };
        assert!(moved.open("v1", &key).is_err());
        Ok(())
    }

    #[test]
    fn seals_and_opens_an_item() -> Result<(), RecordError> {
        let mut rng = Counter::default();
        let key = VaultKey::generate(&mut rng)?;
        let record = ItemRecord::seal("v1", &key, &item(), None, &mut rng)?;
        assert!(!record.content.windows(7).any(|w| w == b"hunter2"));
        assert!(!record.content.windows(6).any(|w| w == b"GitHub"));
        assert_eq!(record.open("v1", &key)?, item());
        Ok(())
    }

    #[test]
    fn keeps_the_item_key_across_edits() -> Result<(), RecordError> {
        let mut rng = Counter::default();
        let key = VaultKey::generate(&mut rng)?;
        let first = ItemRecord::seal("v1", &key, &item(), None, &mut rng)?;
        let mut edited = item();
        edited.title = "GitHub work".into();
        let second = ItemRecord::seal("v1", &key, &edited, Some(&first), &mut rng)?;
        assert_eq!(first.key, second.key);
        assert_eq!(second.open("v1", &key)?.title, "GitHub work");
        Ok(())
    }

    #[test]
    fn will_not_open_in_another_vault_or_under_another_id() -> Result<(), RecordError> {
        let mut rng = Counter::default();
        let key = VaultKey::generate(&mut rng)?;
        let record = ItemRecord::seal("v1", &key, &item(), None, &mut rng)?;
        assert!(record.open("v2", &key).is_err());
        let moved = ItemRecord {
            id: ItemId("item-2".into()),
            ..record
        };
        assert!(moved.open("v1", &key).is_err());
        Ok(())
    }

    #[test]
    fn refuses_items_too_large_for_a_record() -> Result<(), RecordError> {
        let mut rng = Counter::default();
        let key = VaultKey::generate(&mut rng)?;
        let mut big = item();
        big.fields
            .insert("notes".into(), Field::new("x".repeat(MAX_ITEM_CONTENT_BYTES)));
        let sealed = ItemRecord::seal("v1", &key, &big, None, &mut rng);
        assert!(matches!(sealed, Err(RecordError::TooLarge { .. })));
        Ok(())
    }

    #[test]
    fn names_zones_and_types() {
        assert_eq!(zone_name("abc"), "vault-abc");
        assert_eq!(RecordType::ALL.map(RecordType::name).len(), 16);
        assert!(RecordType::ALL.iter().all(|t| !t.fields().is_empty()));
    }
}
