use std::collections::BTreeMap;

use super::Effect;
use super::{Device, Item, ItemId};

pub const DEFAULT_VAULT: &str = "personal";
// 묘비는 30일 둔다. 그보다 오래 꺼져 있던 기기의 수정은 되살아날 수 있다.
pub const TOMBSTONE_KEEP_MS: u64 = 30 * 24 * 60 * 60 * 1000;

// 상태 하나가 금고 하나다. 여러 금고(가족·팀)는 금고마다 상태를 둔다.
#[derive(Debug, Clone)]
pub struct State {
    vault: String,
    items: BTreeMap<ItemId, Item>,
    tombstones: BTreeMap<ItemId, u64>,
    devices: BTreeMap<String, Device>,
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
            tombstones: BTreeMap::new(),
            devices: BTreeMap::new(),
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

    pub fn is_tombstoned(&self, id: &ItemId) -> bool {
        self.tombstones.contains_key(id)
    }

    pub fn tombstones(&self) -> impl Iterator<Item = (&ItemId, u64)> {
        self.tombstones.iter().map(|(id, at)| (id, *at))
    }

    pub fn devices(&self) -> impl Iterator<Item = &Device> {
        self.devices.values()
    }

    pub fn device(&self, id: &str) -> Option<&Device> {
        self.devices.get(id)
    }

    pub fn prune_tombstones(&mut self, now_ms: u64) {
        self.tombstones
            .retain(|_, at| now_ms.saturating_sub(*at) < TOMBSTONE_KEEP_MS);
    }

    pub fn apply(&mut self, effect: &Effect) {
        match effect {
            Effect::PutItem(item) => {
                if !self.tombstones.contains_key(&item.id) {
                    self.items.insert(item.id.clone(), (**item).clone());
                }
            }
            Effect::DeleteItem { id, deleted_ms } => {
                self.items.remove(id);
                let at = self.tombstones.entry(id.clone()).or_default();
                *at = (*at).max(*deleted_ms);
            }
            Effect::PutDevice(device) => {
                self.devices.insert(device.id.clone(), device.clone());
            }
            Effect::RemoveDevice { id } => {
                self.devices.remove(id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{State, TOMBSTONE_KEEP_MS};
    use crate::model::{Effect, Item, ItemId};

    #[test]
    fn tombstones_keep_old_edits_from_coming_back() {
        let mut state = State::default();
        let item = Item::new(ItemId("a".into()), "login", "GitHub", 1);
        state.apply(&Effect::PutItem(Box::new(item.clone())));
        state.apply(&Effect::DeleteItem {
            id: item.id.clone(),
            deleted_ms: 10,
        });
        state.apply(&Effect::PutItem(Box::new(item.clone())));
        assert!(state.item(&item.id).is_none());
        state.prune_tombstones(10 + TOMBSTONE_KEEP_MS);
        assert!(!state.is_tombstoned(&item.id));
    }
}
