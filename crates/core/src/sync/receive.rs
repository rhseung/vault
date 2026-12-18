use crate::crypto::KeyBundle;
use crate::model::{Clock, Effect, State};
use crate::sync::merge::merge;
use crate::sync::record::{ItemRecord, RecordError};

#[derive(Debug, thiserror::Error)]
pub enum ReceiveError {
    #[error("this account has no key for vault `{0}`")]
    NoVaultKey(String),
    #[error(transparent)]
    Record(#[from] RecordError),
}

// 받은 레코드를 열어 내 판과 합친다. 합친 결과가 받은 판과 다르면(내 쪽 변경이 있으면) true다.
pub fn receive(
    state: &mut State,
    keys: &KeyBundle,
    record: &ItemRecord,
    clock: Option<&mut Clock>,
) -> Result<bool, ReceiveError> {
    let vault = state.vault().to_owned();
    let key = keys
        .vaults
        .get(&vault)
        .ok_or_else(|| ReceiveError::NoVaultKey(vault.clone()))?;
    let remote = record.open(&vault, key)?;
    if let Some(clock) = clock {
        for at in remote.observed() {
            clock.observe(at);
        }
    }
    let merged = match state.item(&remote.id) {
        Some(local) => merge(local, &remote),
        None => remote.clone(),
    };
    let changed = merged != remote;
    state.apply(&Effect::PutItem(Box::new(merged)));
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{ReceiveError, receive};
    use crate::crypto::test_rng::Counter;
    use crate::crypto::{AccountKeys, KeyBundle, VaultKey};
    use crate::model::{Field, Item, ItemId, State};
    use crate::sync::record::ItemRecord;

    #[test]
    fn opens_and_applies_a_record() -> Result<(), Box<dyn std::error::Error>> {
        let mut rng = Counter::default();
        let key = VaultKey::generate(&mut rng)?;
        let mut item = Item::new(ItemId("i".into()), "login", "GitHub", 1);
        item.fields.insert("password".into(), Field::new("hunter2"));
        let record = ItemRecord::seal("personal", &key, &item, None, &mut rng)?;
        let keys = KeyBundle {
            vaults: BTreeMap::from([("personal".to_owned(), key)]),
            account: AccountKeys::generate(&mut rng)?,
        };
        let mut state = State::default();
        assert!(!receive(&mut state, &keys, &record, None)?);
        assert_eq!(state.item(&item.id), Some(&item));
        let mut other = State::named("work");
        assert!(matches!(
            receive(&mut other, &keys, &record, None),
            Err(ReceiveError::NoVaultKey(_))
        ));
        Ok(())
    }
}
