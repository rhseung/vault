mod aad;
mod envelope;
mod error;
mod kdf;
mod key;
mod keys;
mod otp;
mod passkey;
mod recovery;

pub use aad::{Context, RecordKind};
pub use envelope::{FORMAT_VERSION, NONCE_LEN, TAG_LEN, open, seal};
pub use error::CryptoError;
pub use kdf::{ATTACHMENT_INFO, KEYBUNDLE_INFO, RECOVERY_INFO, derive};
pub use key::{KEY_LEN, SymmetricKey};
pub use keys::{AccountKeys, AccountPublicKeys, ItemKey, KeyBundle, RootKey, VaultKey};
pub use otp::{OtpAlgorithm, OtpCode, OtpError, Totp, TotpWindow};
pub use passkey::{
    Assertion, CREDENTIAL_ID_LEN, ES256, PasskeyKey, flags as passkey_flags, generate_credential_id,
    next_sign_count,
};
pub use recovery::{RECOVERY_KEY_CHARS, RecoveryKey, RecoveryKeyError, RecoverySlot};

#[cfg(test)]
pub(crate) mod test_rng;
