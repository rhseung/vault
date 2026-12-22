mod aad;
mod emergency;
mod envelope;
mod error;
mod kdf;
mod key;
mod keys;
mod link;
mod otp;
mod passkey;
mod recovery;
mod share;

pub use aad::{Context, RecordKind};
pub use emergency::{
    EmergencyRequest, EmergencyStatus, sign_emergency_denial, sign_emergency_request,
    verify_emergency_denial, verify_emergency_request,
};
pub use envelope::{FORMAT_VERSION, NONCE_LEN, TAG_LEN, open, seal};
pub use error::CryptoError;
pub use kdf::{ATTACHMENT_INFO, KEYBUNDLE_INFO, RECOVERY_INFO, derive};
pub use key::{KEY_LEN, SymmetricKey};
pub use keys::{AccountKeys, AccountPublicKeys, ItemKey, KeyBundle, RootKey, VAULT_INFO_RECORD, VaultKey};
pub use link::{LINK_INFO, SealedLink};
pub use otp::{OtpAlgorithm, OtpCode, OtpError, Totp, TotpWindow};
pub use passkey::{
    Assertion, CREDENTIAL_ID_LEN, ES256, PasskeyKey, flags as passkey_flags, generate_credential_id,
    next_sign_count,
};
pub use recovery::{RECOVERY_KEY_CHARS, RecoveryKey, RecoveryKeyError, RecoverySlot};
pub use share::{
    INVITE_PREFIX, SHAREKEY_INFO, ShareKey, fingerprint, invite_code, key_id, parse_invite_code,
    safety_number,
};

#[cfg(test)]
pub(crate) mod test_rng;
