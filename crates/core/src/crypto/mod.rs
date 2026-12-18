mod aad;
mod envelope;
mod error;
mod kdf;
mod key;
mod keys;
mod recovery;

pub use aad::{Context, RecordKind};
pub use envelope::{FORMAT_VERSION, NONCE_LEN, TAG_LEN, open, seal};
pub use error::CryptoError;
pub use kdf::{ATTACHMENT_INFO, KEYBUNDLE_INFO, RECOVERY_INFO, derive};
pub use key::{KEY_LEN, SymmetricKey};
pub use keys::{AccountKeys, AccountPublicKeys, ItemKey, KeyBundle, RootKey, VaultKey};
pub use recovery::{RECOVERY_KEY_CHARS, RecoveryKey, RecoveryKeyError, RecoverySlot};

#[cfg(test)]
pub(crate) mod test_rng;
