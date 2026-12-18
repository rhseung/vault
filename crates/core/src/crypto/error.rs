#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CryptoError {
    #[error("the random number source failed")]
    Entropy,
    #[error("key must be {expected} bytes")]
    KeyLength { expected: usize },
    #[error("identifier is too long to bind to a ciphertext")]
    IdTooLong,
    #[error("ciphertext is too short")]
    Truncated,
    #[error("ciphertext format version {0} is not supported")]
    UnsupportedVersion(u8),
    #[error("ciphertext could not be decrypted")]
    Decrypt,
    #[error("the key is malformed")]
    InvalidKey,
    #[error("signature does not verify")]
    Signature,
}
