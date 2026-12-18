use serde::Serialize;

use super::{Item, ItemId};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "effect", rename_all = "kebab-case")]
pub enum Effect {
    PutItem(Item),
    DeleteItem { id: ItemId },
}
