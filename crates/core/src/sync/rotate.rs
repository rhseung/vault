use rand_core::TryCryptoRng;

use crate::crypto::{KeyBundle, VaultKey};
use crate::model::State;
use crate::sync::record::{DeviceRecord, ItemRecord, RecordError};

#[derive(Debug)]
pub struct Rotation {
    pub items: Vec<ItemRecord>,
    pub devices: Vec<DeviceRecord>,
}

#[derive(Debug, thiserror::Error)]
pub enum RotateError {
    #[error("this account has no key for vault `{0}`")]
    NoVaultKey(String),
    #[error(transparent)]
    Record(#[from] RecordError),
}

// 금고 키와 모든 항목 키를 새로 만들고 항목과 기기 레코드를 다시 봉인한다.
// 항목 키만 다시 감싸면 옛 금고 키를 가진 쪽이 옛 항목 키로 새 내용을 계속 풀 수 있다.
// 다 봉인한 뒤에야 묶음을 바꾸므로 중간에 실패하면 아무것도 바뀌지 않는다.
// 올리는 순서: 바뀐 KeyBundle을 먼저, 그다음 레코드. 묶음을 아직 못 받은 기기가 옛 키로 올린 레코드는
// 받는 쪽이 옛 키로 열어 합친 뒤 새 키로 다시 올린다(receive).
pub fn rotate_vault_key<R: TryCryptoRng + ?Sized>(
    state: &State,
    bundle: &mut KeyBundle,
    now_ms: u64,
    rng: &mut R,
) -> Result<Rotation, RotateError> {
    let vault = state.vault();
    if !bundle.vaults.contains_key(vault) {
        return Err(RotateError::NoVaultKey(vault.to_owned()));
    }
    let key = VaultKey::generate(rng).map_err(RecordError::from)?;
    let items = state
        .records()
        .map(|item| ItemRecord::seal(vault, &key, item, None, rng))
        .collect::<Result<Vec<_>, _>>()?;
    let devices = state
        .devices()
        .map(|device| DeviceRecord::seal(vault, &key, device, rng))
        .collect::<Result<Vec<_>, _>>()?;
    bundle.replace_vault_key(vault, key, now_ms);
    Ok(Rotation { items, devices })
}

#[cfg(test)]
mod tests {
    use super::rotate_vault_key;
    use crate::crypto::test_rng::Counter;
    use crate::crypto::{AccountKeys, KeyBundle, VaultKey};
    use crate::model::{Effect, Field, Item, ItemId, State};
    use crate::sync::receive::receive;
    use crate::sync::record::ItemRecord;

    #[test]
    fn rotation_makes_new_item_keys_and_still_reads_late_old_records()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut rng = Counter::default();
        let mut bundle = KeyBundle::new(AccountKeys::generate(&mut rng)?);
        bundle
            .vaults
            .insert("personal".into(), VaultKey::generate(&mut rng)?);
        let old_key = bundle.vaults.get("personal").cloned().ok_or("no key")?;

        let mut item = Item::new(ItemId("i".into()), "login", "GitHub", 1);
        item.fields.insert("password".into(), Field::new("hunter2"));
        let mut state = State::default();
        state.apply(&Effect::PutItem(Box::new(item.clone())));
        let before = ItemRecord::seal("personal", &old_key, &item, None, &mut rng)?;

        let rotation = rotate_vault_key(&state, &mut bundle, 5, &mut rng)?;
        assert_eq!(rotation.items.len(), 1);
        let after = &rotation.items[0];
        assert_ne!(after.key, before.key);
        assert!(after.open("personal", &old_key).is_err());
        let new_key = bundle.vaults.get("personal").ok_or("no key")?;
        assert_eq!(after.open("personal", new_key)?, item);

        let mut other = State::default();
        assert!(receive(&mut other, &bundle, &before, None)?);
        assert!(!receive(&mut other, &bundle, after, None)?);
        Ok(())
    }
}
