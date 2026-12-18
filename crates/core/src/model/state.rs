use std::collections::BTreeMap;

use super::Effect;
use super::{Item, ItemId};

pub const DEFAULT_VAULT: &str = "personal";

// 상태 하나가 금고 하나다. 여러 금고(가족·팀)는 금고마다 상태를 둔다.
#[derive(Debug, Clone)]
pub struct State {
    vault: String,
    items: BTreeMap<ItemId, Item>,
}

impl Default for State {
    fn default() -> Self {
        Self::named(DEFAULT_VAULT)
    }
}

impl State {
    pub fn named(vault: impl Into<String>) -> Self {
        Self {
            vault: vault.into(),
            items: BTreeMap::new(),
        }
    }

    pub fn vault(&self) -> &str {
        &self.vault
    }

    pub fn item(&self, id: &ItemId) -> Option<&Item> {
        self.items.get(id)
    }

    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.items.values()
    }

    pub fn apply(&mut self, effect: &Effect) {
        match effect {
            Effect::PutItem(item) => {
                self.items.insert(item.id.clone(), (**item).clone());
            }
            Effect::DeleteItem { id } => {
                self.items.remove(id);
            }
        }
    }
}
