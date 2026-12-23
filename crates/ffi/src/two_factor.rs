use vault_core::crypto::Totp;
use vault_core::model::{self, RecoveryCodes};

use crate::CoreError;

/// Keeps only the recovery codes from pasted or recognized text.
#[uniffi::export]
#[must_use]
pub fn parse_recovery_codes(text: &str) -> Vec<String> {
    RecoveryCodes::parse(text)
}

/// A line of recognized text. The origin is the top left corner and both axes run from 0 to 1.
#[derive(uniffi::Record)]
pub struct ScreenLine {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(uniffi::Record)]
pub struct ScreenRecoveryCodes {
    pub codes: Vec<String>,
    /// A title such as "Recovery codes" stands right above the codes.
    pub titled: bool,
    /// No title was found, and one would change the answer.
    pub wants_title: bool,
}

impl std::fmt::Debug for ScreenLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScreenLine").finish_non_exhaustive()
    }
}

impl std::fmt::Debug for ScreenRecoveryCodes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScreenRecoveryCodes")
            .field("titled", &self.titled)
            .finish_non_exhaustive()
    }
}

/// Finds recovery codes among all the text on a screen, looking for a title in `titles`.
#[uniffi::export]
#[must_use]
pub fn find_recovery_codes(lines: Vec<ScreenLine>, titles: Vec<ScreenLine>) -> ScreenRecoveryCodes {
    let convert = |lines: Vec<ScreenLine>| -> Vec<model::RecognizedLine> {
        lines
            .into_iter()
            .map(|l| model::RecognizedLine {
                text: l.text,
                x: l.x,
                y: l.y,
                width: l.width,
                height: l.height,
            })
            .collect()
    };
    let found = model::find_recovery_codes(&convert(lines), &convert(titles));
    ScreenRecoveryCodes {
        codes: found.codes,
        titled: found.titled,
        wants_title: found.wants_title,
    }
}

/// Turns Cyrillic letters that text recognition mistook for Latin ones back into Latin.
#[uniffi::export]
#[must_use]
pub fn fold_lookalikes(text: &str) -> String {
    model::fold_lookalikes(text)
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

#[derive(Clone, uniffi::Record)]
pub struct TotpNow {
    pub code: String,
    pub remaining: u64,
    pub period: u64,
}

impl std::fmt::Debug for TotpNow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TotpNow")
            .field("period", &self.period)
            .finish_non_exhaustive()
    }
}

/// The code an `otpauth://totp/` link gives at a moment. The widget uses it without opening the vault.
///
/// # Errors
/// The link is not a valid TOTP link.
#[uniffi::export]
pub fn totp_code(uri: &str, unix_seconds: u64) -> Result<TotpNow, CoreError> {
    let totp = Totp::parse(uri).map_err(|e| CoreError::Op(e.to_string()))?;
    let window = totp.window(unix_seconds);
    Ok(TotpNow {
        code: window.current.expose().to_owned(),
        remaining: window.remaining,
        period: window.period,
    })
}

#[cfg(test)]
mod tests {
    use super::{otpauth_from_secret, totp_code};

    #[test]
    fn codes_follow_rfc_6238() {
        // RFC 6238 부록 B의 SHA-1 시험값(비밀 "12345678901234567890", 8자리).
        let uri = "otpauth://totp/x?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&digits=8";
        let now = totp_code(uri, 59).ok();
        assert_eq!(now.as_ref().map(|n| n.code.as_str()), Some("94287082"));
        assert_eq!(now.map(|n| n.remaining), Some(1));
        assert!(totp_code("https://example.com", 0).is_err());
    }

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
