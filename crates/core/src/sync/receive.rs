use crate::crypto::KeyBundle;
use crate::model::{Clock, Effect, Item, State};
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
    let (remote, stale_key) = open_with_any_key(keys, &vault, record)?;
    if let Some(clock) = clock {
        for at in remote.observed() {
            clock.observe(at);
        }
    }
    let merged = match state.record(&remote.id) {
        Some(local) => merge(local, &remote),
        None => remote.clone(),
    };
    // 옛 금고 키로 봉인된 레코드는 내용이 같아도 새 키로 다시 올린다.
    let changed = stale_key || merged != remote;
    state.apply(&Effect::PutItem(Box::new(merged)));
    Ok(changed)
}

fn open_with_any_key(
    keys: &KeyBundle,
    vault: &str,
    record: &ItemRecord,
) -> Result<(Item, bool), ReceiveError> {
    let mut last = None;
    for (n, key) in keys.vault_keys(vault).enumerate() {
        match record.open(vault, key) {
            Ok(item) => return Ok((item, n > 0)),
            Err(e) => last = Some(e),
        }
    }
    Err(last.map_or_else(
        || ReceiveError::NoVaultKey(vault.to_owned()),
        ReceiveError::Record,
    ))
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
            retired: BTreeMap::new(),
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
