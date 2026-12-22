use vault_core::crypto::ItemKey;

use crate::sync::{OsRng, crypto};
use crate::{Core, CoreError};

#[uniffi::export]
impl Core {
    /// Seals a file for an item. `item_key` is the wrapped key of the item's record, as `seal_item` returned it.
    ///
    /// # Errors
    /// Locked, or the key does not unwrap with this vault's keys.
    pub fn seal_attachment(
        &self,
        item: &str,
        item_key: &[u8],
        attachment: &str,
        plaintext: &[u8],
    ) -> Result<Vec<u8>, CoreError> {
        let key = self.item_key(item, item_key)?;
        key.seal_attachment(item, attachment, plaintext, &mut OsRng)
            .map_err(crypto)
    }

    /// # Errors
    /// Locked, or the file does not open with this item key.
    pub fn open_attachment(
        &self,
        item: &str,
        item_key: &[u8],
        attachment: &str,
        sealed: &[u8],
    ) -> Result<Vec<u8>, CoreError> {
        let key = self.item_key(item, item_key)?;
        Ok(key
            .open_attachment(item, attachment, sealed)
            .map_err(crypto)?
            .to_vec())
    }
}

impl Core {
    // 금고 키를 바꾼 직후에는 아직 옛 키로 감싼 항목 키가 남아 있을 수 있어 옛 키도 차례로 시도한다.
    fn item_key(&self, item: &str, wrapped: &[u8]) -> Result<ItemKey, CoreError> {
        let vault = self.vault_name()?;
        let keys = self.keys.lock().map_err(|_| CoreError::Poisoned)?;
        let bundle = keys.as_ref().ok_or(CoreError::Locked)?;
        let mut last = CoreError::Locked;
        for key in bundle.vault_keys(&vault) {
            match key.unwrap_item_key(&vault, item, wrapped) {
                Ok(key) => return Ok(key),
                Err(e) => last = crypto(e),
            }
        }
        Err(last)
    }
}

#[cfg(test)]
mod tests {
    use crate::{CallerInfo, Core, CoreError, EnvInfo};

    #[test]
    fn files_open_with_the_item_record_key() -> Result<(), CoreError> {
        let core = Core::new();
        core.create_account(&[3; 32], "account")?;
        let env = EnvInfo {
            now_ms: 1,
            device: "test".into(),
            seed: vec![7; 16],
            caller: CallerInfo::Human,
            approved: false,
        };
        core.run(
            "item.create".into(),
            r#"{"type":"secure-note","title":"Lease"}"#,
            env,
        )?;
        let id = core.item_ids()?.into_iter().next().ok_or(CoreError::NotFound)?;
        let record = core.seal_item(id.clone(), None)?;
        let sealed = core.seal_attachment(&id, &record.key, "scan", b"fake pdf")?;
        let opened = core.open_attachment(&id, &record.key, "scan", &sealed)?;
        assert_eq!(opened, b"fake pdf");
        assert!(core.open_attachment(&id, &record.key, "other", &sealed).is_err());
        Ok(())
    }
}
