use vault_core::crypto::Totp;
use vault_core::model::RecoveryCodes;

use crate::CoreError;

/// Keeps only the recovery codes from pasted or recognized text.
#[uniffi::export]
#[must_use]
pub fn parse_recovery_codes(text: &str) -> Vec<String> {
    RecoveryCodes::parse(text)
}

/// Builds an `otpauth://totp/` link from a setup key a site shows next to its QR code.
///
/// # Errors
/// The key is not Base32.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn otpauth_from_secret(
    secret: &str,
    issuer: Option<String>,
    account: Option<String>,
) -> Result<String, CoreError> {
    let secret: String = secret
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let encode = |s: &str| -> String {
        s.bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
                    char::from(b).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect()
    };
    let label = match (&issuer, &account) {
        (Some(i), Some(a)) => format!("{}:{}", encode(i), encode(a)),
        (Some(name), None) | (None, Some(name)) => encode(name),
        (None, None) => "Vault".into(),
    };
    let mut uri = format!("otpauth://totp/{label}?secret={secret}");
    if let Some(issuer) = &issuer {
        uri.push_str("&issuer=");
        uri.push_str(&encode(issuer));
    }
    Totp::parse(&uri).map_err(|e| CoreError::Op(e.to_string()))?;
    Ok(uri)
}

#[cfg(test)]
mod tests {
    use super::otpauth_from_secret;

    #[test]
    fn setup_keys_become_links() {
        let uri = otpauth_from_secret(
            "jbsw y3dp ehpk 3pxp",
            Some("Acme Corp".into()),
            Some("me@x.test".into()),
        );
        assert_eq!(
            uri.ok().as_deref(),
            Some("otpauth://totp/Acme%20Corp:me%40x.test?secret=JBSWY3DPEHPK3PXP&issuer=Acme%20Corp")
        );
        assert!(otpauth_from_secret("not base32 !!", None, None).is_err());
    }
}
