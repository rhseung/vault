mod aad;
mod envelope;
mod error;
mod key;
mod otp;
mod passkey;

pub use aad::{Context, RecordKind};
pub use envelope::{FORMAT_VERSION, NONCE_LEN, TAG_LEN, open, seal};
pub use error::CryptoError;
pub use key::{KEY_LEN, SymmetricKey};
pub use otp::{OtpAlgorithm, OtpCode, OtpError, Totp, TotpWindow};
pub use passkey::{
    Assertion, CREDENTIAL_ID_LEN, ES256, PasskeyKey, flags as passkey_flags, generate_credential_id,
    next_sign_count,
};

#[cfg(test)]
pub(crate) mod test_rng;
