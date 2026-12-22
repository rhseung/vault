use core::fmt::{self, Write as _};

use data_encoding::{BASE32_NOPAD, Encoding, Specification};
use hmac::EagerHash;
use hmac::{Hmac, KeyInit, Mac};
use sha1::Sha1;
use sha2::{Sha256, Sha512};
use zeroize::Zeroizing;

const MAX_DIGITS: u32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OtpAlgorithm {
    Sha1,
    Sha256,
    Sha512,
}

impl OtpAlgorithm {
    fn parse(name: &str) -> Option<Self> {
        match name.to_ascii_uppercase().as_str() {
            "SHA1" => Some(Self::Sha1),
            "SHA256" => Some(Self::Sha256),
            "SHA512" => Some(Self::Sha512),
            _ => None,
        }
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Sha1 => "SHA1",
            Self::Sha256 => "SHA256",
            Self::Sha512 => "SHA512",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum OtpError {
    #[error("not an otpauth://totp URI")]
    NotTotp,
    #[error("the secret is missing")]
    MissingSecret,
    #[error("the secret is not valid base32")]
    InvalidSecret,
    #[error("unsupported {0}")]
    Unsupported(&'static str),
    #[error("malformed percent-encoding")]
    Encoding,
}

#[derive(Clone)]
pub struct Totp {
    secret: Zeroizing<Vec<u8>>,
    algorithm: OtpAlgorithm,
    digits: u32,
    period: u64,
    issuer: Option<String>,
    account: Option<String>,
}

pub struct OtpCode(Zeroizing<String>);

impl OtpCode {
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for OtpCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OtpCode(***)")
    }
}

#[derive(Debug)]
pub struct TotpWindow {
    pub current: OtpCode,
    pub next: OtpCode,
    pub remaining: u64,
    pub period: u64,
}

impl Totp {
    /// # Errors
    /// The URI is not `otpauth://totp/`, the secret is missing or not base32, or a parameter is out of range.
    pub fn parse(uri: &str) -> Result<Self, OtpError> {
        let rest = strip_prefix_ignore_case(uri, "otpauth://totp/").ok_or(OtpError::NotTotp)?;
        let (label, query) = rest.split_once('?').unwrap_or((rest, ""));
        let label = decode(label)?;
        let (label_issuer, account) = match label.split_once(':') {
            Some((issuer, account)) => (Some(issuer.trim().to_owned()), account.trim().to_owned()),
            None => (None, label.trim().to_owned()),
        };

        let mut secret = None;
        let mut issuer = None;
        let mut algorithm = OtpAlgorithm::Sha1;
        let mut digits = 6;
        let mut period = 30;
        for pair in query.split('&').filter(|p| !p.is_empty()) {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let value = Zeroizing::new(decode(value)?);
            match key.to_ascii_lowercase().as_str() {
                "secret" => secret = Some(decode_secret(&value)?),
                "issuer" => issuer = Some(value.trim().to_owned()),
                "algorithm" => {
                    algorithm = OtpAlgorithm::parse(&value).ok_or(OtpError::Unsupported("algorithm"))?;
                }
                "digits" => digits = value.parse().map_err(|_| OtpError::Unsupported("digits"))?,
                "period" => period = value.parse().map_err(|_| OtpError::Unsupported("period"))?,
                _ => {}
            }
        }

        Self::new(secret.ok_or(OtpError::MissingSecret)?, algorithm, digits, period).map(|totp| Self {
            issuer: issuer.or(label_issuer).filter(|s| !s.is_empty()),
            account: Some(account).filter(|s| !s.is_empty()),
            ..totp
        })
    }

    /// # Errors
    /// The secret is empty, `digits` is outside 6..=10, or `period` is zero.
    pub fn new(
        secret: Zeroizing<Vec<u8>>,
        algorithm: OtpAlgorithm,
        digits: u32,
        period: u64,
    ) -> Result<Self, OtpError> {
        if secret.is_empty() {
            return Err(OtpError::MissingSecret);
        }
        if !(6..=MAX_DIGITS).contains(&digits) {
            return Err(OtpError::Unsupported("digits"));
        }
        if period == 0 {
            return Err(OtpError::Unsupported("period"));
        }
        Ok(Self {
            secret,
            algorithm,
            digits,
            period,
            issuer: None,
            account: None,
        })
    }

    #[must_use]
    pub fn with_label(self, issuer: &str, account: &str) -> Self {
        Self {
            issuer: Some(issuer.trim().to_owned()).filter(|s| !s.is_empty()),
            account: Some(account.trim().to_owned()).filter(|s| !s.is_empty()),
            ..self
        }
    }

    #[must_use]
    pub fn algorithm(&self) -> OtpAlgorithm {
        self.algorithm
    }

    #[must_use]
    pub fn digits(&self) -> u32 {
        self.digits
    }

    #[must_use]
    pub fn period(&self) -> u64 {
        self.period
    }

    #[must_use]
    pub fn issuer(&self) -> Option<&str> {
        self.issuer.as_deref()
    }

    #[must_use]
    pub fn account(&self) -> Option<&str> {
        self.account.as_deref()
    }

    #[must_use]
    pub fn code_at(&self, unix_seconds: u64) -> OtpCode {
        self.hotp(unix_seconds / self.period)
    }

    #[must_use]
    pub fn window(&self, unix_seconds: u64) -> TotpWindow {
        let step = unix_seconds / self.period;
        TotpWindow {
            current: self.hotp(step),
            next: self.hotp(step.saturating_add(1)),
            remaining: self.period - unix_seconds % self.period,
            period: self.period,
        }
    }

    #[must_use]
    pub fn to_uri(&self) -> Zeroizing<String> {
        let mut uri = Zeroizing::new(String::from("otpauth://totp/"));
        if let Some(issuer) = &self.issuer {
            uri.push_str(&encode(issuer));
            uri.push(':');
        }
        uri.push_str(&encode(self.account.as_deref().unwrap_or_default()));
        uri.push_str("?secret=");
        uri.push_str(&Zeroizing::new(BASE32_NOPAD.encode(&self.secret)));
        if let Some(issuer) = &self.issuer {
            let _ = write!(uri, "&issuer={}", encode(issuer));
        }
        let _ = write!(
            uri,
            "&algorithm={}&digits={}&period={}",
            self.algorithm.name(),
            self.digits,
            self.period
        );
        uri
    }

    fn hotp(&self, counter: u64) -> OtpCode {
        let digest = match self.algorithm {
            OtpAlgorithm::Sha1 => mac::<Sha1>(&self.secret, counter),
            OtpAlgorithm::Sha256 => mac::<Sha256>(&self.secret, counter),
            OtpAlgorithm::Sha512 => mac::<Sha512>(&self.secret, counter),
        };
        let offset = usize::from(digest.last().copied().unwrap_or_default() & 0x0f);
        let mut word = [0u8; 4];
        if let Some(bytes) = digest.get(offset..offset + 4) {
            word.copy_from_slice(bytes);
        }
        let binary = u64::from(u32::from_be_bytes(word) & 0x7fff_ffff);
        let value = binary % 10u64.pow(self.digits);
        OtpCode(Zeroizing::new(format!(
            "{value:0width$}",
            width = self.digits as usize
        )))
    }
}

impl fmt::Debug for Totp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Totp")
            .field("secret", &"***")
            .field("algorithm", &self.algorithm)
            .field("digits", &self.digits)
            .field("period", &self.period)
            .finish_non_exhaustive()
    }
}

fn mac<D: EagerHash>(key: &[u8], counter: u64) -> Zeroizing<Vec<u8>>
where
    Hmac<D>: KeyInit + Mac,
{
    let Ok(mut mac) = <Hmac<D> as KeyInit>::new_from_slice(key) else {
        return Zeroizing::new(Vec::new());
    };
    mac.update(&counter.to_be_bytes());
    Zeroizing::new(mac.finalize().into_bytes().to_vec())
}

// 사용자가 손으로 옮겨 적은 시드는 소문자, 공백, '=' 패딩, 끝 비트가 0이 아닌 경우가 흔하다.
fn decode_secret(text: &str) -> Result<Zeroizing<Vec<u8>>, OtpError> {
    let cleaned: Zeroizing<String> = Zeroizing::new(
        text.chars()
            .filter(|c| !c.is_whitespace() && *c != '-' && *c != '=')
            .map(|c| c.to_ascii_uppercase())
            .collect(),
    );
    let decoded = lenient_base32()?
        .decode(cleaned.as_bytes())
        .map_err(|_| OtpError::InvalidSecret)?;
    let decoded = Zeroizing::new(decoded);
    if decoded.is_empty() {
        return Err(OtpError::MissingSecret);
    }
    Ok(decoded)
}

fn lenient_base32() -> Result<Encoding, OtpError> {
    let mut spec = Specification::new();
    spec.symbols.push_str("ABCDEFGHIJKLMNOPQRSTUVWXYZ234567");
    spec.check_trailing_bits = false;
    spec.encoding().map_err(|_| OtpError::InvalidSecret)
}

fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| &text[prefix.len()..])
}

fn decode(text: &str) -> Result<String, OtpError> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                let hex = bytes.get(i + 1..i + 3).ok_or(OtpError::Encoding)?;
                let hex = core::str::from_utf8(hex).map_err(|_| OtpError::Encoding)?;
                out.push(u8::from_str_radix(hex, 16).map_err(|_| OtpError::Encoding)?);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| OtpError::Encoding)
}

fn encode(text: &str) -> String {
    text.bytes().fold(String::new(), |mut out, b| {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
        out
    })
}

#[cfg(test)]
mod tests {
    use zeroize::Zeroizing;

    use super::{OtpAlgorithm, OtpError, Totp};

    type TestResult = Result<(), OtpError>;

    // RFC 6238 부록 B. 시드는 알고리즘마다 출력 길이에 맞춰 늘린 ASCII 문자열이다.
    fn rfc_totp(algorithm: OtpAlgorithm) -> Result<Totp, OtpError> {
        let seed: &[u8] = match algorithm {
            OtpAlgorithm::Sha1 => b"12345678901234567890",
            OtpAlgorithm::Sha256 => b"12345678901234567890123456789012",
            OtpAlgorithm::Sha512 => b"1234567890123456789012345678901234567890123456789012345678901234",
        };
        Totp::new(Zeroizing::new(seed.to_vec()), algorithm, 8, 30)
    }

    #[test]
    fn rfc_6238_vectors() -> TestResult {
        let cases: [(u64, &str, &str, &str); 6] = [
            (59, "94287082", "46119246", "90693936"),
            (1_111_111_109, "07081804", "68084774", "25091201"),
            (1_111_111_111, "14050471", "67062674", "99943326"),
            (1_234_567_890, "89005924", "91819424", "93441116"),
            (2_000_000_000, "69279037", "90698825", "38618901"),
            (20_000_000_000, "65353130", "77737706", "47863826"),
        ];
        let sha1 = rfc_totp(OtpAlgorithm::Sha1)?;
        let sha256 = rfc_totp(OtpAlgorithm::Sha256)?;
        let sha512 = rfc_totp(OtpAlgorithm::Sha512)?;
        for (time, a, b, c) in cases {
            assert_eq!(sha1.code_at(time).expose(), a, "SHA1 at {time}");
            assert_eq!(sha256.code_at(time).expose(), b, "SHA256 at {time}");
            assert_eq!(sha512.code_at(time).expose(), c, "SHA512 at {time}");
        }
        Ok(())
    }

    #[test]
    fn window_gives_remaining_and_next() -> TestResult {
        let totp = rfc_totp(OtpAlgorithm::Sha1)?;
        let window = totp.window(1_111_111_109);
        assert_eq!(window.current.expose(), "07081804");
        assert_eq!(window.next.expose(), totp.code_at(1_111_111_110).expose());
        assert_eq!(window.remaining, 1);
        assert_eq!(totp.window(1_111_111_110).remaining, 30);
        Ok(())
    }

    #[test]
    fn parses_google_authenticator_uri() -> TestResult {
        let totp = Totp::parse(
            "otpauth://totp/Example%20Co:alice%40example.com?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=Example+Co&algorithm=SHA1&digits=8&period=30",
        )?;
        assert_eq!(totp.issuer(), Some("Example Co"));
        assert_eq!(totp.account(), Some("alice@example.com"));
        assert_eq!(totp.digits(), 8);
        assert_eq!(totp.code_at(59).expose(), "94287082");
        Ok(())
    }

    #[test]
    fn defaults_and_lenient_secret() -> TestResult {
        let totp = Totp::parse("OTPAUTH://TOTP/alice?secret=gezd gnbv gy3t qojq gezd gnbv gy3t qojq====")?;
        assert_eq!(totp.algorithm(), OtpAlgorithm::Sha1);
        assert_eq!(totp.digits(), 6);
        assert_eq!(totp.period(), 30);
        assert_eq!(totp.issuer(), None);
        assert_eq!(totp.code_at(59).expose(), "287082");
        Ok(())
    }

    #[test]
    fn sha256_and_period_from_uri() -> TestResult {
        let totp = Totp::parse(
            "otpauth://totp/x?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZA&algorithm=sha256&digits=8&period=60",
        )?;
        assert_eq!(totp.algorithm(), OtpAlgorithm::Sha256);
        assert_eq!(totp.code_at(119).expose(), "46119246");
        Ok(())
    }

    #[test]
    fn uri_round_trip() -> TestResult {
        let uri = "otpauth://totp/Example%20Co:alice%40example.com?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=Example%20Co&algorithm=SHA512&digits=7&period=45";
        let totp = Totp::parse(uri)?;
        assert_eq!(totp.to_uri().as_str(), uri);
        Ok(())
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(
            Totp::parse("otpauth://hotp/x?secret=GEZDGNBV").err(),
            Some(OtpError::NotTotp)
        );
        assert_eq!(
            Totp::parse("otpauth://totp/x").err(),
            Some(OtpError::MissingSecret)
        );
        assert_eq!(
            Totp::parse("otpauth://totp/x?secret=1!").err(),
            Some(OtpError::InvalidSecret)
        );
        assert_eq!(
            Totp::parse("otpauth://totp/x?secret=GEZDGNBV&digits=5").err(),
            Some(OtpError::Unsupported("digits"))
        );
        assert_eq!(
            Totp::parse("otpauth://totp/x?secret=GEZDGNBV&period=0").err(),
            Some(OtpError::Unsupported("period"))
        );
        assert_eq!(
            Totp::parse("otpauth://totp/x?secret=GEZDGNBV&algorithm=MD5").err(),
            Some(OtpError::Unsupported("algorithm"))
        );
        assert_eq!(
            Totp::parse("otpauth://totp/x?secret=%G1").err(),
            Some(OtpError::Encoding)
        );
    }

    #[test]
    fn formatting_hides_secret_and_code() -> TestResult {
        let totp = rfc_totp(OtpAlgorithm::Sha1)?;
        let debug = format!("{totp:?}");
        assert!(!debug.contains("1234"));
        assert_eq!(format!("{:?}", totp.code_at(59)), "OtpCode(***)");
        Ok(())
    }
}
