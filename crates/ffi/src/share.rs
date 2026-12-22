use std::sync::{Arc, Mutex};

use vault_core::crypto::{
    AccountPublicKeys, RootKey, ShareKey, VAULT_INFO_RECORD, VaultKey, fingerprint, invite_code, key_id,
    parse_invite_code, safety_number,
};
use vault_core::model::State;

use crate::sync::{OsRng, crypto};
use crate::{Core, CoreError};

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PublicKeys {
    pub exchange: Vec<u8>,
    pub signing: Vec<u8>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct MemberIdentity {
    pub keys: PublicKeys,
    /// The `Member` record name in a shared zone.
    pub record: String,
    pub fingerprint: String,
    /// What the QR code holds.
    pub invite_code: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SharedKeyRecord {
    /// `sharekey-<id>`
    pub record: String,
    pub sealed: Vec<u8>,
}

#[uniffi::export]
impl Core {
    /// A core for another vault (a shared one) that uses the same keys as `keys_from`.
    #[uniffi::constructor]
    #[must_use]
    pub fn for_vault(vault: String, keys_from: &Core) -> Self {
        Self {
            state: Mutex::new(State::named(vault)),
            clock: Mutex::default(),
            keys: Arc::clone(&keys_from.keys),
        }
    }

    /// # Errors
    /// Locked.
    pub fn identity(&self) -> Result<MemberIdentity, CoreError> {
        let keys = self.keys.lock().map_err(|_| CoreError::Poisoned)?;
        let public = keys.as_ref().ok_or(CoreError::Locked)?.account.public();
        Ok(identity(&public))
    }

    /// Adds a new vault key for this core's vault and returns the resealed key bundle. Save it before any record of the vault.
    ///
    /// # Errors
    /// Locked, or the vault already has a key.
    pub fn create_shared_vault(&self, root_key: &[u8], account: &str) -> Result<Vec<u8>, CoreError> {
        let vault = self.vault_name()?;
        let key = VaultKey::generate(&mut OsRng).map_err(crypto)?;
        self.add_vault_key(root_key, account, &vault, key)
    }

    /// For a member who has checked the sender's safety number: opens the shared vault key and adds it to the bundle.
    /// After the owner rotates the key, the old one is kept as retired so records sealed before the rotation still open.
    /// Returns the resealed key bundle.
    ///
    /// # Errors
    /// Locked, the record was not sealed for this account, or not signed by `sender`.
    pub fn accept_shared_key(
        &self,
        root_key: &[u8],
        account: &str,
        sealed: &[u8],
        sender: &PublicKeys,
        now_ms: u64,
    ) -> Result<Vec<u8>, CoreError> {
        let vault = self.vault_name()?;
        let sender = public_keys(sender)?;
        let root = RootKey::from_slice(root_key).map_err(crypto)?;
        let mut keys = self.keys.lock().map_err(|_| CoreError::Poisoned)?;
        let bundle = keys.as_mut().ok_or(CoreError::Locked)?;
        let key = ShareKey::open(sealed, &vault, &bundle.account, &sender).map_err(crypto)?;
        let mut next = bundle.clone();
        if next
            .vaults
            .get(&vault)
            .is_some_and(|current| current.expose() == key.expose())
        {
            return next.seal(&root, account, &mut OsRng).map_err(crypto);
        }
        next.replace_vault_key(&vault, key, now_ms);
        let resealed = next.seal(&root, account, &mut OsRng).map_err(crypto)?;
        *bundle = next;
        Ok(resealed)
    }

    /// Whether this core already holds a key for its vault.
    #[must_use]
    pub fn has_vault_key(&self) -> bool {
        let Ok(vault) = self.vault_name() else {
            return false;
        };
        self.keys.lock().is_ok_and(|keys| {
            keys.as_ref()
                .is_some_and(|bundle| bundle.vaults.contains_key(&vault))
        })
    }

    /// Seals this vault's key for a member whose safety number the owner checked.
    ///
    /// # Errors
    /// Locked, or the member's keys are malformed.
    pub fn grant_shared_key(&self, member: &PublicKeys) -> Result<SharedKeyRecord, CoreError> {
        let vault = self.vault_name()?;
        let member = public_keys(member)?;
        let keys = self.keys.lock().map_err(|_| CoreError::Poisoned)?;
        let bundle = keys.as_ref().ok_or(CoreError::Locked)?;
        let key = bundle.vaults.get(&vault).ok_or(CoreError::Locked)?;
        let sealed = ShareKey::seal(key, &vault, &member, &bundle.account, &mut OsRng).map_err(crypto)?;
        Ok(SharedKeyRecord {
            record: ShareKey::record_name(&member),
            sealed,
        })
    }

    /// Drops a shared vault's key after leaving it. Returns the resealed key bundle.
    ///
    /// # Errors
    /// Locked.
    pub fn forget_shared_vault(&self, root_key: &[u8], account: &str) -> Result<Vec<u8>, CoreError> {
        let vault = self.vault_name()?;
        let root = RootKey::from_slice(root_key).map_err(crypto)?;
        let mut keys = self.keys.lock().map_err(|_| CoreError::Poisoned)?;
        let bundle = keys.as_mut().ok_or(CoreError::Locked)?;
        let mut next = bundle.clone();
        next.vaults.remove(&vault);
        next.retired.remove(&vault);
        let sealed = next.seal(&root, account, &mut OsRng).map_err(crypto)?;
        *bundle = next;
        Ok(sealed)
    }

    /// Seals the vault's display name for the `vaultinfo` record.
    ///
    /// # Errors
    /// Locked.
    pub fn seal_vault_info(&self, name: &str) -> Result<Vec<u8>, CoreError> {
        let vault = self.vault_name()?;
        self.with_key(&vault, |key| {
            key.seal_info(&vault, name.as_bytes(), &mut OsRng).map_err(crypto)
        })
    }

    /// # Errors
    /// Locked or the record is not this vault's.
    pub fn open_vault_info(&self, sealed: &[u8]) -> Result<String, CoreError> {
        let vault = self.vault_name()?;
        self.with_key(&vault, |key| {
            let plain = key.open_info(&vault, sealed).map_err(crypto)?;
            String::from_utf8(plain.to_vec()).map_err(|_| CoreError::ItemCodec)
        })
    }
}

impl Core {
    fn add_vault_key(
        &self,
        root_key: &[u8],
        account: &str,
        vault: &str,
        key: VaultKey,
    ) -> Result<Vec<u8>, CoreError> {
        let root = RootKey::from_slice(root_key).map_err(crypto)?;
        let mut keys = self.keys.lock().map_err(|_| CoreError::Poisoned)?;
        let bundle = keys.as_mut().ok_or(CoreError::Locked)?;
        if bundle.vaults.contains_key(vault) {
            return Err(CoreError::Op(format!("vault {vault} already has a key")));
        }
        let mut next = bundle.clone();
        next.vaults.insert(vault.to_owned(), key);
        let sealed = next.seal(&root, account, &mut OsRng).map_err(crypto)?;
        *bundle = next;
        Ok(sealed)
    }

    fn with_key<T>(
        &self,
        vault: &str,
        f: impl FnOnce(&VaultKey) -> Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        let keys = self.keys.lock().map_err(|_| CoreError::Poisoned)?;
        let bundle = keys.as_ref().ok_or(CoreError::Locked)?;
        f(bundle.vaults.get(vault).ok_or(CoreError::Locked)?)
    }
}

#[uniffi::export]
#[must_use]
pub fn vault_info_record() -> String {
    VAULT_INFO_RECORD.to_owned()
}

/// The 60-digit number both people read aloud or compare on screen.
///
/// # Errors
/// A key is malformed.
#[uniffi::export]
pub fn shared_safety_number(mine: &PublicKeys, theirs: &PublicKeys) -> Result<String, CoreError> {
    Ok(safety_number(&public_keys(mine)?, &public_keys(theirs)?))
}

/// Reads a scanned `VAULT-MEMBER:` code.
///
/// # Errors
/// Not a member code.
#[uniffi::export]
pub fn member_from_invite(code: &str) -> Result<MemberIdentity, CoreError> {
    Ok(identity(&parse_invite_code(code).map_err(crypto)?))
}

/// The identity behind a `Member` record's public keys.
///
/// # Errors
/// A key is malformed.
#[uniffi::export]
pub fn member_identity(keys: &PublicKeys) -> Result<MemberIdentity, CoreError> {
    Ok(identity(&public_keys(keys)?))
}

fn identity(keys: &AccountPublicKeys) -> MemberIdentity {
    MemberIdentity {
        keys: PublicKeys {
            exchange: keys.exchange.to_vec(),
            signing: keys.signing.to_vec(),
        },
        record: format!("member-{}", key_id(keys)),
        fingerprint: fingerprint(keys),
        invite_code: invite_code(keys),
    }
}

pub(crate) fn public_keys(keys: &PublicKeys) -> Result<AccountPublicKeys, CoreError> {
    let bad = || CoreError::Op("public key must be 32 bytes".into());
    Ok(AccountPublicKeys {
        exchange: keys.exchange.as_slice().try_into().map_err(|_| bad())?,
        signing: keys.signing.as_slice().try_into().map_err(|_| bad())?,
    })
}

#[cfg(test)]
mod tests {
    use super::{PublicKeys, shared_safety_number};
    use crate::{Core, CoreError};

    const ROOT: [u8; 32] = [9; 32];

    fn account(name: &str) -> Result<Core, CoreError> {
        let core = Core::new();
        core.create_account(&ROOT, name)?;
        Ok(core)
    }

    #[test]
    fn an_owner_shares_a_vault_and_the_member_opens_its_records() -> Result<(), CoreError> {
        let owner = account("owner")?;
        let member = account("member")?;
        let family = Core::for_vault("family".into(), &owner);
        family.create_shared_vault(&ROOT, "owner")?;
        let info = family.seal_vault_info("가족")?;

        let owner_id = owner.identity()?;
        let member_id = member.identity()?;
        assert_eq!(
            shared_safety_number(&owner_id.keys, &member_id.keys)?,
            shared_safety_number(&member_id.keys, &owner_id.keys)?
        );
        let granted = family.grant_shared_key(&member_id.keys)?;
        assert_eq!(
            granted.record,
            format!("sharekey-{}", &member_id.record["member-".len()..])
        );

        let joined = Core::for_vault("family".into(), &member);
        let stranger = PublicKeys {
            exchange: vec![1; 32],
            signing: member_id.keys.signing.clone(),
        };
        assert!(
            joined
                .accept_shared_key(&ROOT, "member", &granted.sealed, &stranger, 1)
                .is_err()
        );
        assert!(!joined.has_vault_key());
        joined.accept_shared_key(&ROOT, "member", &granted.sealed, &owner_id.keys, 1)?;
        assert!(joined.has_vault_key());
        joined.accept_shared_key(&ROOT, "member", &granted.sealed, &owner_id.keys, 2)?;
        assert_eq!(joined.open_vault_info(&info)?, "가족");
        assert!(member.is_unlocked());

        member.lock()?;
        assert!(!joined.is_unlocked());
        Ok(())
    }

    #[test]
    fn leaving_forgets_only_that_vault() -> Result<(), CoreError> {
        let owner = account("owner")?;
        let team = Core::for_vault("team".into(), &owner);
        team.create_shared_vault(&ROOT, "owner")?;
        assert!(team.create_shared_vault(&ROOT, "owner").is_err());
        team.forget_shared_vault(&ROOT, "owner")?;
        assert!(team.seal_vault_info("팀").is_err());
        Ok(())
    }
}
