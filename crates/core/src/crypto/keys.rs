use std::collections::BTreeMap;
use std::fmt;

use ed25519_dalek::{Signature, Signer as _, SigningKey, Verifier as _, VerifyingKey};
use rand_core::TryCryptoRng;
use serde::{Deserialize, Serialize};
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroizing;

use super::kdf::{ATTACHMENT_INFO, KEYBUNDLE_INFO, derive};
use super::{Context, CryptoError, KEY_LEN, RecordKind, SymmetricKey, open, seal};

macro_rules! key_type {
    ($name:ident) => {
        #[derive(Clone)]
        pub struct $name(SymmetricKey);

        impl $name {
            pub fn generate<R: TryCryptoRng + ?Sized>(rng: &mut R) -> Result<Self, CryptoError> {
                SymmetricKey::generate(rng).map(Self)
            }

            pub fn from_slice(bytes: &[u8]) -> Result<Self, CryptoError> {
                SymmetricKey::from_slice(bytes).map(Self)
            }

            pub fn expose(&self) -> &[u8; KEY_LEN] {
                self.0.expose()
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({:02x?})", stringify!($name), self.expose())
            }
        }
    };
}

key_type!(RootKey);
key_type!(VaultKey);
key_type!(ItemKey);

const BUNDLE_RECORD: &str = "keybundle";
pub const VAULT_INFO_RECORD: &str = "vaultinfo";
const BUNDLE_LAYOUT_V1: u8 = 1;
const BUNDLE_LAYOUT: u8 = 2;
// 교체한 옛 금고 키는 이만큼 둔다. 교체를 모르고 옛 키로 봉인한 다른 기기의 레코드를 열어 새 키로 다시 올리기 위해서다.
pub const RETIRED_KEY_KEEP_MS: u64 = 30 * 24 * 60 * 60 * 1000;

impl RootKey {
    fn keybundle_key(&self) -> Result<SymmetricKey, CryptoError> {
        derive(&self.0, &[KEYBUNDLE_INFO.as_bytes()])
    }
}

impl VaultKey {
    pub fn wrap_item_key<R: TryCryptoRng + ?Sized>(
        &self,
        vault: &str,
        item: &str,
        key: &ItemKey,
        rng: &mut R,
    ) -> Result<Vec<u8>, CryptoError> {
        seal(&self.0, &item_key_context(vault, item), key.expose(), rng)
    }

    pub fn unwrap_item_key(&self, vault: &str, item: &str, wrapped: &[u8]) -> Result<ItemKey, CryptoError> {
        ItemKey::from_slice(&open(&self.0, &item_key_context(vault, item), wrapped)?)
    }

    pub fn seal_device<R: TryCryptoRng + ?Sized>(
        &self,
        vault: &str,
        device: &str,
        plaintext: &[u8],
        rng: &mut R,
    ) -> Result<Vec<u8>, CryptoError> {
        seal(&self.0, &device_context(vault, device), plaintext, rng)
    }

    pub fn open_device(
        &self,
        vault: &str,
        device: &str,
        sealed: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
        open(&self.0, &device_context(vault, device), sealed)
    }

    pub fn seal_approval<R: TryCryptoRng + ?Sized>(
        &self,
        vault: &str,
        approval: &str,
        plaintext: &[u8],
        rng: &mut R,
    ) -> Result<Vec<u8>, CryptoError> {
        seal(&self.0, &approval_context(vault, approval), plaintext, rng)
    }

    pub fn open_approval(
        &self,
        vault: &str,
        approval: &str,
        sealed: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
        open(&self.0, &approval_context(vault, approval), sealed)
    }

    // 공유 금고의 이름처럼 금고 전체에 하나인 정보. 레코드 이름은 vaultinfo 하나다.
    pub fn seal_info<R: TryCryptoRng + ?Sized>(
        &self,
        vault: &str,
        plaintext: &[u8],
        rng: &mut R,
    ) -> Result<Vec<u8>, CryptoError> {
        seal(&self.0, &info_context(vault), plaintext, rng)
    }

    pub fn open_info(&self, vault: &str, sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
        open(&self.0, &info_context(vault), sealed)
    }

    // 항목을 다른 금고로 옮길 때 내용 암호문은 그대로 두고 항목 키만 새 금고 키로 다시 감싼다.
    pub fn rewrap_item_key<R: TryCryptoRng + ?Sized>(
        &self,
        from_vault: &str,
        to: &Self,
        to_vault: &str,
        item: &str,
        wrapped: &[u8],
        rng: &mut R,
    ) -> Result<Vec<u8>, CryptoError> {
        let key = self.unwrap_item_key(from_vault, item, wrapped)?;
        to.wrap_item_key(to_vault, item, &key, rng)
    }
}

impl ItemKey {
    pub fn seal_content<R: TryCryptoRng + ?Sized>(
        &self,
        vault: &str,
        item: &str,
        plaintext: &[u8],
        rng: &mut R,
    ) -> Result<Vec<u8>, CryptoError> {
        seal(&self.0, &content_context(vault, item), plaintext, rng)
    }

    pub fn open_content(
        &self,
        vault: &str,
        item: &str,
        sealed: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
        open(&self.0, &content_context(vault, item), sealed)
    }

    pub fn attachment_key(&self, attachment: &str) -> Result<SymmetricKey, CryptoError> {
        derive(
            &self.0,
            &[ATTACHMENT_INFO.as_bytes(), b"/", attachment.as_bytes()],
        )
    }

    pub fn seal_attachment<R: TryCryptoRng + ?Sized>(
        &self,
        item: &str,
        attachment: &str,
        plaintext: &[u8],
        rng: &mut R,
    ) -> Result<Vec<u8>, CryptoError> {
        let key = self.attachment_key(attachment)?;
        seal(&key, &attachment_context(item, attachment), plaintext, rng)
    }

    pub fn open_attachment(
        &self,
        item: &str,
        attachment: &str,
        sealed: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
        let key = self.attachment_key(attachment)?;
        open(&key, &attachment_context(item, attachment), sealed)
    }
}

// 첨부파일은 금고 대신 항목 ID에 묶는다. 항목을 다른 금고로 옮겨도 항목 키만 다시 감싸고 파일은 그대로 둔다.
fn attachment_context<'a>(item: &'a str, attachment: &'a str) -> Context<'a> {
    Context {
        vault: item,
        record: attachment,
        kind: RecordKind::Attachment,
    }
}

fn info_context(vault: &str) -> Context<'_> {
    Context {
        vault,
        record: VAULT_INFO_RECORD,
        kind: RecordKind::VaultInfo,
    }
}

fn approval_context<'a>(vault: &'a str, approval: &'a str) -> Context<'a> {
    Context {
        vault,
        record: approval,
        kind: RecordKind::Approval,
    }
}

fn device_context<'a>(vault: &'a str, device: &'a str) -> Context<'a> {
    Context {
        vault,
        record: device,
        kind: RecordKind::Device,
    }
}

fn item_key_context<'a>(vault: &'a str, item: &'a str) -> Context<'a> {
    Context {
        vault,
        record: item,
        kind: RecordKind::ItemKey,
    }
}

fn content_context<'a>(vault: &'a str, item: &'a str) -> Context<'a> {
    Context {
        vault,
        record: item,
        kind: RecordKind::Item,
    }
}

#[derive(Clone)]
pub struct AccountKeys {
    exchange: StaticSecret,
    signing: SigningKey,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountPublicKeys {
    pub exchange: [u8; 32],
    pub signing: [u8; 32],
}

impl AccountKeys {
    pub fn generate<R: TryCryptoRng + ?Sized>(rng: &mut R) -> Result<Self, CryptoError> {
        let mut exchange = Zeroizing::new([0u8; 32]);
        let mut signing = Zeroizing::new([0u8; 32]);
        rng.try_fill_bytes(exchange.as_mut())
            .map_err(|_| CryptoError::Entropy)?;
        rng.try_fill_bytes(signing.as_mut())
            .map_err(|_| CryptoError::Entropy)?;
        Ok(Self::from_secrets(&exchange, &signing))
    }

    fn from_secrets(exchange: &[u8; 32], signing: &[u8; 32]) -> Self {
        Self {
            exchange: StaticSecret::from(*exchange),
            signing: SigningKey::from_bytes(signing),
        }
    }

    pub fn public(&self) -> AccountPublicKeys {
        AccountPublicKeys {
            exchange: PublicKey::from(&self.exchange).to_bytes(),
            signing: self.signing.verifying_key().to_bytes(),
        }
    }

    pub fn exchange_secret(&self) -> &StaticSecret {
        &self.exchange
    }

    pub fn sign(&self, message: &[u8]) -> [u8; 64] {
        self.signing.sign(message).to_bytes()
    }
}

impl fmt::Debug for AccountKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AccountKeys(***)")
    }
}

impl AccountPublicKeys {
    pub fn verify(&self, message: &[u8], signature: &[u8; 64]) -> Result<(), CryptoError> {
        let key = VerifyingKey::from_bytes(&self.signing).map_err(|_| CryptoError::Signature)?;
        key.verify(message, &Signature::from_bytes(signature))
            .map_err(|_| CryptoError::Signature)
    }
}

#[derive(Debug, Clone)]
pub struct RetiredKey {
    pub retired_ms: u64,
    pub key: VaultKey,
}

#[derive(Debug, Clone)]
pub struct KeyBundle {
    pub vaults: BTreeMap<String, VaultKey>,
    pub retired: BTreeMap<String, Vec<RetiredKey>>,
    pub account: AccountKeys,
}

impl KeyBundle {
    pub fn new(account: AccountKeys) -> Self {
        Self {
            vaults: BTreeMap::new(),
            retired: BTreeMap::new(),
            account,
        }
    }

    // 지금 키 다음에 옛 키를 새것부터 내놓는다.
    pub fn vault_keys<'a>(&'a self, vault: &str) -> impl Iterator<Item = &'a VaultKey> + 'a {
        let current = self.vaults.get(vault);
        let retired = self
            .retired
            .get(vault)
            .into_iter()
            .flatten()
            .rev()
            .map(|r| &r.key);
        current.into_iter().chain(retired)
    }

    // 새 금고 키를 넣고 지금 키는 옛 키로 옮긴다. 보관 기간이 지난 옛 키는 버린다.
    pub fn replace_vault_key(&mut self, vault: &str, key: VaultKey, now_ms: u64) {
        let retired = self.retired.entry(vault.to_owned()).or_default();
        if let Some(old) = self.vaults.insert(vault.to_owned(), key) {
            retired.push(RetiredKey {
                retired_ms: now_ms,
                key: old,
            });
        }
        retired.retain(|r| now_ms.saturating_sub(r.retired_ms) < RETIRED_KEY_KEEP_MS);
        if retired.is_empty() {
            self.retired.remove(vault);
        }
    }

    pub fn seal<R: TryCryptoRng + ?Sized>(
        &self,
        root: &RootKey,
        account: &str,
        rng: &mut R,
    ) -> Result<Vec<u8>, CryptoError> {
        seal(
            &root.keybundle_key()?,
            &bundle_context(account),
            &self.encode()?,
            rng,
        )
    }

    pub fn open(root: &RootKey, account: &str, sealed: &[u8]) -> Result<Self, CryptoError> {
        Self::decode(&open(&root.keybundle_key()?, &bundle_context(account), sealed)?)
    }

    // 기기 사본은 Secure Enclave 키로 한 번 더 감싸 이 기기 키체인에만 둔다(architecture.md 3.4).
    // 그 감싸기는 플랫폼이 하므로 여기서는 평문 배치를 그대로 내준다.
    pub fn to_device_copy(&self) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
        self.encode()
    }

    pub fn from_device_copy(bytes: &[u8]) -> Result<Self, CryptoError> {
        Self::decode(bytes)
    }

    // 평문 배치: 배치 판(1) | X25519 비밀(32) | Ed25519 비밀(32) | 금고 수(u16) | (ID 길이(u16) | ID | 금고 키(32))*
    //   | 옛 키 수(u16) | (ID 길이(u16) | ID | 교체 시각(u64) | 금고 키(32))*   ← 배치 판 2부터
    // 범용 직렬화기를 거치면 키가 지울 수 없는 버퍼에 복사되므로 직접 쓴다.
    fn encode(&self) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
        let mut out = Zeroizing::new(Vec::with_capacity(67 + self.vaults.len() * 64));
        out.push(BUNDLE_LAYOUT);
        out.extend_from_slice(self.account.exchange.as_bytes());
        out.extend_from_slice(self.account.signing.as_bytes());
        let count = u16::try_from(self.vaults.len()).map_err(|_| CryptoError::IdTooLong)?;
        out.extend_from_slice(&count.to_be_bytes());
        for (id, key) in &self.vaults {
            let len = u16::try_from(id.len()).map_err(|_| CryptoError::IdTooLong)?;
            out.extend_from_slice(&len.to_be_bytes());
            out.extend_from_slice(id.as_bytes());
            out.extend_from_slice(key.expose());
        }
        let retired: Vec<(&String, &RetiredKey)> = self
            .retired
            .iter()
            .flat_map(|(id, keys)| keys.iter().map(move |k| (id, k)))
            .collect();
        let count = u16::try_from(retired.len()).map_err(|_| CryptoError::IdTooLong)?;
        out.extend_from_slice(&count.to_be_bytes());
        for (id, retired) in retired {
            let len = u16::try_from(id.len()).map_err(|_| CryptoError::IdTooLong)?;
            out.extend_from_slice(&len.to_be_bytes());
            out.extend_from_slice(id.as_bytes());
            out.extend_from_slice(&retired.retired_ms.to_be_bytes());
            out.extend_from_slice(retired.key.expose());
        }
        Ok(out)
    }

    fn decode(bytes: &[u8]) -> Result<Self, CryptoError> {
        let mut reader = Reader(bytes);
        let layout = reader.take(1)?[0];
        if layout != BUNDLE_LAYOUT && layout != BUNDLE_LAYOUT_V1 {
            return Err(CryptoError::Decrypt);
        }
        let mut exchange = Zeroizing::new([0u8; 32]);
        let mut signing = Zeroizing::new([0u8; 32]);
        exchange.copy_from_slice(reader.take(32)?);
        signing.copy_from_slice(reader.take(32)?);
        let mut vaults = BTreeMap::new();
        for _ in 0..reader.u16()? {
            let len = usize::from(reader.u16()?);
            let id = std::str::from_utf8(reader.take(len)?).map_err(|_| CryptoError::Decrypt)?;
            vaults.insert(id.to_owned(), VaultKey::from_slice(reader.take(KEY_LEN)?)?);
        }
        let mut retired: BTreeMap<String, Vec<RetiredKey>> = BTreeMap::new();
        if layout == BUNDLE_LAYOUT {
            for _ in 0..reader.u16()? {
                let len = usize::from(reader.u16()?);
                let id = std::str::from_utf8(reader.take(len)?).map_err(|_| CryptoError::Decrypt)?;
                let retired_ms = reader.u64()?;
                let key = VaultKey::from_slice(reader.take(KEY_LEN)?)?;
                retired
                    .entry(id.to_owned())
                    .or_default()
                    .push(RetiredKey { retired_ms, key });
            }
        }
        if !reader.0.is_empty() {
            return Err(CryptoError::Decrypt);
        }
        Ok(Self {
            vaults,
            retired,
            account: AccountKeys::from_secrets(&exchange, &signing),
        })
    }
}

fn bundle_context(account: &str) -> Context<'_> {
    Context {
        vault: account,
        record: BUNDLE_RECORD,
        kind: RecordKind::KeyBundle,
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], CryptoError> {
        if self.0.len() < n {
            return Err(CryptoError::Truncated);
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(head)
    }

    fn u16(&mut self) -> Result<u16, CryptoError> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn u64(&mut self) -> Result<u64, CryptoError> {
        let mut bytes = [0u8; 8];
        bytes.copy_from_slice(self.take(8)?);
        Ok(u64::from_be_bytes(bytes))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{AccountKeys, ItemKey, KeyBundle, RootKey, VaultKey};
    use crate::crypto::CryptoError;
    use crate::crypto::test_rng::Counter;

    fn bundle(rng: &mut Counter) -> Result<KeyBundle, CryptoError> {
        let mut vaults = BTreeMap::new();
        vaults.insert("personal".to_owned(), VaultKey::generate(rng)?);
        vaults.insert("family".to_owned(), VaultKey::generate(rng)?);
        Ok(KeyBundle {
            vaults,
            retired: BTreeMap::new(),
            account: AccountKeys::generate(rng)?,
        })
    }

    #[test]
    fn keybundle_keeps_retired_keys_for_a_while() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let root = RootKey::generate(&mut rng)?;
        let mut original = bundle(&mut rng)?;
        let old = original.vaults.get("personal").cloned();
        original.replace_vault_key("personal", VaultKey::generate(&mut rng)?, 100);
        let sealed = original.seal(&root, "account-1", &mut rng)?;
        let mut opened = KeyBundle::open(&root, "account-1", &sealed)?;
        let keys: Vec<[u8; 32]> = opened.vault_keys("personal").map(|k| *k.expose()).collect();
        assert_eq!(keys.len(), 2);
        assert_eq!(Some(keys[1]), old.map(|k| *k.expose()));
        assert_eq!(opened.retired.get("personal").map(|r| r[0].retired_ms), Some(100));

        opened.replace_vault_key(
            "personal",
            VaultKey::generate(&mut rng)?,
            100 + super::RETIRED_KEY_KEEP_MS,
        );
        assert_eq!(opened.vault_keys("personal").count(), 2);
        Ok(())
    }

    #[test]
    fn keybundle_reads_the_first_layout() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let original = bundle(&mut rng)?;
        let mut v2 = original.encode()?;
        v2[0] = super::BUNDLE_LAYOUT_V1;
        let len = v2.len();
        v2.truncate(len - 2);
        let opened = KeyBundle::decode(&v2)?;
        assert_eq!(opened.vaults.len(), 2);
        assert!(opened.retired.is_empty());
        Ok(())
    }

    #[test]
    fn keybundle_round_trips() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let root = RootKey::generate(&mut rng)?;
        let original = bundle(&mut rng)?;
        let sealed = original.seal(&root, "account-1", &mut rng)?;
        let opened = KeyBundle::open(&root, "account-1", &sealed)?;
        assert_eq!(opened.account.public(), original.account.public());
        assert_eq!(opened.vaults.len(), 2);
        for (id, key) in &original.vaults {
            assert_eq!(opened.vaults.get(id).map(VaultKey::expose), Some(key.expose()));
        }
        Ok(())
    }

    #[test]
    fn keybundle_needs_the_same_root_and_account() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let root = RootKey::generate(&mut rng)?;
        let sealed = bundle(&mut rng)?.seal(&root, "account-1", &mut rng)?;
        let other = RootKey::generate(&mut rng)?;
        assert_eq!(
            KeyBundle::open(&other, "account-1", &sealed).err(),
            Some(CryptoError::Decrypt)
        );
        assert_eq!(
            KeyBundle::open(&root, "account-2", &sealed).err(),
            Some(CryptoError::Decrypt)
        );
        Ok(())
    }

    #[test]
    fn keybundle_key_is_not_the_root_key() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let root = RootKey::generate(&mut rng)?;
        assert_ne!(root.keybundle_key()?.expose(), root.expose());
        Ok(())
    }

    #[test]
    fn item_content_opens_through_the_key_chain() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let vault = VaultKey::generate(&mut rng)?;
        let item = ItemKey::generate(&mut rng)?;
        let wrapped = vault.wrap_item_key("personal", "item-1", &item, &mut rng)?;
        let content = item.seal_content("personal", "item-1", b"{secret}", &mut rng)?;

        let unwrapped = vault.unwrap_item_key("personal", "item-1", &wrapped)?;
        assert_eq!(
            unwrapped.open_content("personal", "item-1", &content)?.as_slice(),
            b"{secret}"
        );
        Ok(())
    }

    #[test]
    fn wrapped_item_key_cannot_be_read_as_content() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let vault = VaultKey::generate(&mut rng)?;
        let item = ItemKey::generate(&mut rng)?;
        let wrapped = vault.wrap_item_key("personal", "item-1", &item, &mut rng)?;
        let as_content = ItemKey::from_slice(vault.expose())?;
        assert_eq!(
            as_content.open_content("personal", "item-1", &wrapped).err(),
            Some(CryptoError::Decrypt)
        );
        Ok(())
    }

    #[test]
    fn moving_an_item_rewraps_only_its_key() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let personal = VaultKey::generate(&mut rng)?;
        let family = VaultKey::generate(&mut rng)?;
        let item = ItemKey::generate(&mut rng)?;
        let wrapped = personal.wrap_item_key("personal", "item-1", &item, &mut rng)?;
        let content = item.seal_content("personal", "item-1", b"note", &mut rng)?;

        let moved = personal.rewrap_item_key("personal", &family, "family", "item-1", &wrapped, &mut rng)?;
        let key = family.unwrap_item_key("family", "item-1", &moved)?;
        assert_eq!(key.expose(), item.expose());
        assert_eq!(
            key.open_content("personal", "item-1", &content)?.as_slice(),
            b"note"
        );
        assert_eq!(
            personal.unwrap_item_key("personal", "item-1", &moved).err(),
            Some(CryptoError::Decrypt)
        );
        Ok(())
    }

    #[test]
    fn attachments_get_their_own_keys() -> Result<(), CryptoError> {
        let item = ItemKey::generate(&mut Counter::default())?;
        let a = item.attachment_key("a")?;
        let b = item.attachment_key("b")?;
        assert_ne!(a.expose(), b.expose());
        assert_ne!(a.expose(), item.expose());
        Ok(())
    }

    #[test]
    fn attachments_open_only_for_their_item_and_id() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let key = ItemKey::generate(&mut rng)?;
        let sealed = key.seal_attachment("item", "scan", b"fake pdf", &mut rng)?;
        assert_eq!(
            key.open_attachment("item", "scan", &sealed)?.as_slice(),
            b"fake pdf"
        );
        assert!(key.open_attachment("other", "scan", &sealed).is_err());
        assert!(key.open_attachment("item", "other", &sealed).is_err());
        Ok(())
    }

    #[test]
    fn signatures_verify_with_the_public_record() -> Result<(), CryptoError> {
        let keys = AccountKeys::generate(&mut Counter::default())?;
        let public = keys.public();
        let signature = keys.sign(b"approve item.create");
        public.verify(b"approve item.create", &signature)?;
        assert_eq!(
            public.verify(b"approve item.delete", &signature),
            Err(CryptoError::Signature)
        );
        Ok(())
    }

    #[test]
    fn exchange_keys_agree() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let alice = AccountKeys::generate(&mut rng)?;
        let bob = AccountKeys::generate(&mut rng)?;
        let ab = alice
            .exchange_secret()
            .diffie_hellman(&bob.public().exchange.into());
        let ba = bob
            .exchange_secret()
            .diffie_hellman(&alice.public().exchange.into());
        assert_eq!(ab.as_bytes(), ba.as_bytes());
        Ok(())
    }

    #[test]
    fn formatting_hides_keys() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        assert_eq!(format!("{:?}", RootKey::generate(&mut rng)?), "RootKey(***)");
        assert_eq!(
            format!("{:?}", AccountKeys::generate(&mut rng)?),
            "AccountKeys(***)"
        );
        Ok(())
    }
}
