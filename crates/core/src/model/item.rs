use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::{Hlc, Secret, Stamp};

pub const ITEM_SCHEMA: u32 = 1;
pub const SETTINGS_ID: &str = "settings";
pub const SETTINGS_TYPE: &str = "settings";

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
    pub fields: BTreeMap<String, Field>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sections: BTreeMap<String, Section>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub favorite: bool,
    // 아이콘 색 이름. 비우면 기본 세이지. 새 판이 더한 색을 옛 판이 읽어도 잃지 않게 문자열로 둔다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    // 고른 아이콘. "emoji:<글자>", "app:<번들 ID>", "site:<호스트>", "image:<PNG base64>". 비우면 첫 웹사이트 파비콘이나 타입 아이콘.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    // 휴지통에 넣은 시각. 비우면 휴지통 밖이다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trashed_ms: Option<u64>,
    // 보관한 시각. 보관한 항목은 지우지 않지만 목록, 자동완성, 보안 점검에서 빠진다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_ms: Option<u64>,
    // 가입 폼에서 만든 비밀번호를 제출 전에 잃지 않으려고 먼저 저장한 항목. 가입이 끝나면 내린다.
    #[serde(default, skip_serializing_if = "is_false")]
    pub draft: bool,
    pub updated_ms: u64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stamps: BTreeMap<String, Stamp>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub removed: BTreeMap<String, Hlc>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<Revision>,
    // 지운 필드와 섹션은 값만 비우고 라벨, 종류, 시각을 남긴다. 다른 기기가 지우기 전 판으로 고쳐 보내도
    // 합치는 순서와 상관없이 같은 결과가 나오게 하려는 것이다.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dead_fields: BTreeMap<String, Field>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dead_sections: BTreeMap<String, Section>,
    // 새 판의 앱이 더한 키를 옛 판이 읽고 다시 저장해도 잃지 않게, 모르는 키를 그대로 들고 다닌다.
    #[serde(flatten)]
    pub unknown: BTreeMap<String, ciborium::Value>,
}

// 타입 템플릿에 있는 필드는 비어 있는 자리를 타입 정의로 채운다. 사용자 정의 필드는 kind와 label을 직접 갖는다.
// kind를 문자열로 두는 것은 새 판이 더한 종류를 옛 판이 읽어도 항목을 잃지 않게 하려는 것이다.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Field {
    pub value: Secret,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concealed: Option<bool>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub reauth: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_match: Option<String>,
    // 채운 뒤 폼을 바로 제출할지. 없으면 설정의 기본값을 따른다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autosubmit: Option<bool>,
    #[serde(flatten)]
    pub unknown: BTreeMap<String, ciborium::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Section {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub position: String,
    #[serde(flatten)]
    pub unknown: BTreeMap<String, ciborium::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Revision {
    pub field: String,
    pub value: Secret,
    pub at: Hlc,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<Hlc>,
}

impl Revision {
    pub fn cmp_key(&self, other: &Self) -> std::cmp::Ordering {
        (&self.field, &other.at, self.value.expose()).cmp(&(&other.field, &self.at, other.value.expose()))
    }
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_false(value: &bool) -> bool {
    !value
}

impl Field {
    pub fn new(value: impl Into<String>) -> Self {
        Self {
            value: Secret::new(value),
            kind: None,
            label: None,
            section: None,
            position: None,
            concealed: None,
            reauth: false,
            fill: None,
            url_match: None,
            autosubmit: None,
            unknown: BTreeMap::new(),
        }
    }
}

impl Section {
    pub fn new(position: String) -> Self {
        Self {
            label: None,
            position,
            unknown: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ItemCodecError {
    #[error("item could not be encoded")]
    Encode,
    #[error("item could not be decoded")]
    Decode,
}

impl Item {
    // 휴지통에도 보관함에도 없는 항목만 채우기와 점검 대상이다.
    pub fn in_use(&self) -> bool {
        self.trashed_ms.is_none() && self.archived_ms.is_none()
    }

    pub fn is_settings(&self) -> bool {
        self.item_type == SETTINGS_TYPE
    }

    // 태그는 줄바꿈 없이 다듬고 대소문자를 가리지 않고 한 번만 둔다.
    pub fn set_tags<I: IntoIterator<Item = S>, S: AsRef<str>>(&mut self, tags: I) {
        let mut out: Vec<String> = Vec::new();
        for tag in tags {
            let tag = tag.as_ref().replace(['\n', '\r'], " ").trim().to_owned();
            if !tag.is_empty() && !out.iter().any(|t| t.eq_ignore_ascii_case(&tag)) {
                out.push(tag);
            }
        }
        self.tags = out;
    }

    pub fn new(id: ItemId, item_type: impl Into<String>, title: impl Into<String>, updated_ms: u64) -> Self {
        Self {
            schema: ITEM_SCHEMA,
            id,
            item_type: item_type.into(),
            title: title.into(),
            fields: BTreeMap::new(),
            sections: BTreeMap::new(),
            tags: Vec::new(),
            favorite: false,
            color: None,
            icon: None,
            trashed_ms: None,
            archived_ms: None,
            draft: false,
            updated_ms,
            stamps: BTreeMap::new(),
            removed: BTreeMap::new(),
            history: Vec::new(),
            dead_fields: BTreeMap::new(),
            dead_sections: BTreeMap::new(),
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

    use super::{Field, ITEM_SCHEMA, Item, ItemCodecError, ItemId, Section};

    fn github() -> Item {
        let mut item = Item::new(ItemId("i1".into()), "login", "GitHub", 7);
        item.fields.insert("username".into(), Field::new("octo"));
        item.fields.insert("password".into(), Field::new("hunter2"));
        item
    }

    #[test]
    fn round_trips_custom_fields_and_sections() -> Result<(), ItemCodecError> {
        let mut item = github();
        item.sections.insert("s1".into(), Section::new("V".into()));
        let mut pin = Field::new("1234");
        pin.kind = Some("pin".into());
        pin.label = Some("Door".into());
        pin.section = Some("s1".into());
        pin.position = Some("V".into());
        pin.concealed = Some(true);
        pin.reauth = true;
        item.fields.insert("f1".into(), pin);
        assert_eq!(Item::from_cbor(&item.to_cbor()?)?, item);
        Ok(())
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
            map.push((Value::Text("pinned".into()), Value::Bool(true)));
        }
        let mut bytes = Vec::new();
        ciborium::into_writer(&newer, &mut bytes).map_err(|_| ItemCodecError::Encode)?;

        let item = Item::from_cbor(&bytes)?;
        assert!(item.unknown.contains_key("pinned"));
        let again: Value =
            ciborium::from_reader(item.to_cbor()?.as_slice()).map_err(|_| ItemCodecError::Decode)?;
        let kept = again
            .as_map()
            .is_some_and(|map| map.iter().any(|(k, _)| k.as_text() == Some("pinned")));
        assert!(kept);
        Ok(())
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(Item::from_cbor(&[0xff, 0x00]).err(), Some(ItemCodecError::Decode));
    }
}
