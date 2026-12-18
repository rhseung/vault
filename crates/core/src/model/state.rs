use std::collections::BTreeMap;

use super::Effect;
use super::{Item, ItemId};

#[derive(Debug, Default, Clone)]
pub struct State {
    items: BTreeMap<ItemId, Item>,
}

impl State {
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
