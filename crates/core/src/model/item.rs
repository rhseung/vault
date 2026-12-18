use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::Secret;

pub const ITEM_SCHEMA: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct ItemId(pub String);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub schema: u32,
    pub id: ItemId,
    #[serde(rename = "type")]
    pub item_type: String,
    pub title: String,
    pub fields: BTreeMap<String, Secret>,
    pub updated_ms: u64,
    // 새 판의 앱이 더한 키를 옛 판이 읽고 다시 저장해도 잃지 않게, 모르는 키를 그대로 들고 다닌다.
    #[serde(flatten)]
    pub unknown: BTreeMap<String, ciborium::Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ItemCodecError {
    #[error("item could not be encoded")]
    Encode,
    #[error("item could not be decoded")]
    Decode,
}

impl Item {
    pub fn new(id: ItemId, item_type: impl Into<String>, title: impl Into<String>, updated_ms: u64) -> Self {
        Self {
            schema: ITEM_SCHEMA,
            id,
            item_type: item_type.into(),
            title: title.into(),
            fields: BTreeMap::new(),
            updated_ms,
            unknown: BTreeMap::new(),
        }
    }

    pub fn to_cbor(&self) -> Result<Zeroizing<Vec<u8>>, ItemCodecError> {
        let mut bytes = Zeroizing::new(Vec::with_capacity(1024));
        ciborium::into_writer(self, &mut *bytes).map_err(|_| ItemCodecError::Encode)?;
        Ok(bytes)
    }

    pub fn from_cbor(bytes: &[u8]) -> Result<Self, ItemCodecError> {
        ciborium::from_reader(bytes).map_err(|_| ItemCodecError::Decode)
    }
}

#[cfg(test)]
mod tests {
    use ciborium::Value;

    use super::{ITEM_SCHEMA, Item, ItemCodecError, ItemId};
    use crate::model::Secret;

    fn github() -> Item {
        let mut item = Item::new(ItemId("i1".into()), "login", "GitHub", 7);
        item.fields.insert("username".into(), Secret::new("octo"));
        item.fields.insert("password".into(), Secret::new("hunter2"));
        item
    }

    #[test]
    fn round_trips_through_cbor() -> Result<(), ItemCodecError> {
        let item = github();
        assert_eq!(Item::from_cbor(&item.to_cbor()?)?, item);
        Ok(())
    }

    #[test]
    fn records_the_schema_version() -> Result<(), ItemCodecError> {
        let value: Value =
            ciborium::from_reader(github().to_cbor()?.as_slice()).map_err(|_| ItemCodecError::Decode)?;
        let schema = value
            .as_map()
            .and_then(|map| map.iter().find(|(k, _)| k.as_text() == Some("schema")))
            .and_then(|(_, v)| v.as_integer());
        assert_eq!(schema, Some(ITEM_SCHEMA.into()));
        Ok(())
    }

    #[test]
    fn keeps_keys_from_newer_versions() -> Result<(), ItemCodecError> {
        let mut newer: Value =
            ciborium::from_reader(github().to_cbor()?.as_slice()).map_err(|_| ItemCodecError::Decode)?;
        if let Some(map) = newer.as_map_mut() {
            map.push((
                Value::Text("sections".into()),
                Value::Array(vec![Value::Text("two-factor".into())]),
            ));
        }
        let mut bytes = Vec::new();
        ciborium::into_writer(&newer, &mut bytes).map_err(|_| ItemCodecError::Encode)?;

        let item = Item::from_cbor(&bytes)?;
        assert!(item.unknown.contains_key("sections"));
        let again: Value =
            ciborium::from_reader(item.to_cbor()?.as_slice()).map_err(|_| ItemCodecError::Decode)?;
        let kept = again
            .as_map()
            .is_some_and(|map| map.iter().any(|(k, _)| k.as_text() == Some("sections")));
        assert!(kept);
        Ok(())
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(Item::from_cbor(&[0xff, 0x00]).err(), Some(ItemCodecError::Decode));
    }
}
