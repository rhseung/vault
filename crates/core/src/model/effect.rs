use serde::Serialize;

use super::{Device, Item, ItemId};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "effect", rename_all = "kebab-case")]
pub enum Effect {
    PutItem(Box<Item>),
    // 영구 삭제. 묘비를 남겨 다른 기기의 오래된 수정이 되살리지 못하게 한다.
    DeleteItem { id: ItemId, deleted_ms: u64 },
    PutDevice(Device),
    RemoveDevice { id: String },
}
