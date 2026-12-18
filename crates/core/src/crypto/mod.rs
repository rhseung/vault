mod aad;
mod envelope;
mod error;
mod key;

pub use aad::{Context, RecordKind};
pub use envelope::{FORMAT_VERSION, NONCE_LEN, TAG_LEN, open, seal};
pub use error::CryptoError;
pub use key::{KEY_LEN, SymmetricKey};

#[cfg(test)]
pub(crate) mod test_rng;
