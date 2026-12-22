use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use vault_core::crypto::{OtpAlgorithm, Totp};
use vault_core::import::draft::Draft;
use zeroize::Zeroizing;

use crate::{Format, ImportError, Parsed, Skipped, Source};

pub static FORMAT: Format = Format {
    id: "otpauth-migration",
    name: "Google Authenticator 이전 QR",
    guide: "Google Authenticator → 메뉴 → 계정 이전 → 계정 내보내기. 나오는 QR을 iPhone 카메라 인식으로 한 장씩 읽거나, 읽은 otpauth-migration:// 줄을 한 줄에 하나씩 붙여 넣는다. 여러 장이면 전부 읽는다.",
    plaintext: true,
    detect,
    parse,
};

const SCHEME: &str = "otpauth-migration://";

fn lines<'a>(source: &'a Source<'_>) -> impl Iterator<Item = &'a str> {
    source
        .text()
        .into_iter()
        .flat_map(str::lines)
        .map(str::trim)
        .filter(|line| !line.is_empty())
}

fn detect(source: &Source<'_>) -> bool {
    let mut any = false;
    for line in lines(source) {
        if !(starts_with(line, SCHEME) || starts_with(line, "otpauth://")) {
            return false;
        }
        any |= starts_with(line, SCHEME);
    }
    any
}

fn starts_with(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|p| p.eq_ignore_ascii_case(prefix))
}

fn malformed(message: &str) -> ImportError {
    ImportError::Malformed(message.to_owned())
}

fn percent_decode(text: &str) -> Result<Zeroizing<Vec<u8>>, ImportError> {
    let bytes = text.as_bytes();
    let mut out = Zeroizing::new(Vec::with_capacity(bytes.len()));
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                let hex = text
                    .get(i + 1..i + 3)
                    .ok_or_else(|| malformed("broken percent-encoding"))?;
                out.push(u8::from_str_radix(hex, 16).map_err(|_| malformed("broken percent-encoding"))?);
                i += 3;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    Ok(out)
}

fn payload(line: &str) -> Result<Zeroizing<Vec<u8>>, ImportError> {
    let query = line.split_once('?').map_or("", |(_, q)| q);
    let data = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("data="))
        .ok_or_else(|| malformed("the QR has no data"))?;
    let text = percent_decode(data)?;
    let mut base64 = Zeroizing::new(String::from_utf8_lossy(&text).replace(' ', "+"));
    while !base64.len().is_multiple_of(4) {
        base64.push('=');
    }
    STANDARD
        .decode(base64.as_bytes())
        .map(Zeroizing::new)
        .map_err(|_| malformed("the QR data is not base64"))
}

// protobuf 와이어 형식 중 이 메시지가 쓰는 varint와 길이 붙은 값만 읽는다.
struct Reader<'a> {
    bytes: &'a [u8],
}

enum Wire<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
}

impl<'a> Reader<'a> {
    fn varint(&mut self) -> Result<u64, ImportError> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let (&byte, rest) = self
                .bytes
                .split_first()
                .ok_or_else(|| malformed("truncated QR data"))?;
            self.bytes = rest;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(malformed("bad varint in QR data"))
    }

    fn next(&mut self) -> Result<Option<(u64, Wire<'a>)>, ImportError> {
        if self.bytes.is_empty() {
            return Ok(None);
        }
        let key = self.varint()?;
        let wire = match key & 7 {
            0 => Wire::Varint(self.varint()?),
            2 => {
                let len = usize::try_from(self.varint()?).map_err(|_| malformed("bad length"))?;
                if len > self.bytes.len() {
                    return Err(malformed("truncated QR data"));
                }
                let (value, rest) = self.bytes.split_at(len);
                self.bytes = rest;
                Wire::Bytes(value)
            }
            _ => return Err(malformed("unexpected field in QR data")),
        };
        Ok(Some((key >> 3, wire)))
    }
}

#[derive(Default)]
struct Account {
    secret: Zeroizing<Vec<u8>>,
    name: String,
    issuer: String,
    algorithm: u64,
    digits: u64,
    kind: u64,
}

#[derive(Default)]
struct Batch {
    accounts: Vec<Account>,
    size: u64,
    index: u64,
    id: u64,
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn account(bytes: &[u8]) -> Result<Account, ImportError> {
    let mut reader = Reader { bytes };
    let mut out = Account::default();
    while let Some((field, wire)) = reader.next()? {
        match (field, wire) {
            (1, Wire::Bytes(b)) => out.secret = Zeroizing::new(b.to_vec()),
            (2, Wire::Bytes(b)) => out.name = text(b),
            (3, Wire::Bytes(b)) => out.issuer = text(b),
            (4, Wire::Varint(v)) => out.algorithm = v,
            (5, Wire::Varint(v)) => out.digits = v,
            (6, Wire::Varint(v)) => out.kind = v,
            _ => {}
        }
    }
    Ok(out)
}

fn batch(bytes: &[u8]) -> Result<Batch, ImportError> {
    let mut reader = Reader { bytes };
    let mut out = Batch::default();
    while let Some((field, wire)) = reader.next()? {
        match (field, wire) {
            (1, Wire::Bytes(b)) => out.accounts.push(account(b)?),
            (3, Wire::Varint(v)) => out.size = v,
            (4, Wire::Varint(v)) => out.index = v,
            (5, Wire::Varint(v)) => out.id = v,
            _ => {}
        }
    }
    Ok(out)
}

// 이름은 "발급자:계정"인 경우가 많다. 발급자 칸이 비었으면 앞부분을 발급자로 쓴다.
fn label(account: &Account) -> (String, String) {
    let (prefix, name) = account
        .name
        .split_once(':')
        .map_or(("", account.name.as_str()), |(p, n)| (p.trim(), n.trim()));
    let issuer = if account.issuer.trim().is_empty() {
        prefix
    } else {
        account.issuer.trim()
    };
    (issuer.to_owned(), name.trim().to_owned())
}

fn draft(account: &Account) -> Result<Draft, String> {
    if account.kind == 1 {
        return Err("counter-based (HOTP) codes are not supported".into());
    }
    let algorithm = match account.algorithm {
        0 | 1 => OtpAlgorithm::Sha1,
        2 => OtpAlgorithm::Sha256,
        3 => OtpAlgorithm::Sha512,
        _ => return Err("MD5 codes are not supported".into()),
    };
    let digits = if account.digits == 2 { 8 } else { 6 };
    let (issuer, name) = label(account);
    let totp = Totp::new(account.secret.clone(), algorithm, digits, 30)
        .map_err(|e| e.to_string())?
        .with_label(&issuer, &name);
    let title = if issuer.is_empty() { name.clone() } else { issuer };
    let mut draft = Draft::login(if title.is_empty() { "2FA" } else { &title });
    if !name.is_empty() {
        draft.set("username", &name);
    }
    draft.set("otp", &totp.to_uri());
    draft.source_type = Some("otpauth-migration".into());
    Ok(draft)
}

fn parse(source: &Source<'_>) -> Result<Parsed, ImportError> {
    let mut parsed = Parsed::default();
    let mut seen: std::collections::BTreeMap<u64, (u64, std::collections::BTreeSet<u64>)> =
        std::collections::BTreeMap::new();
    let mut any = false;
    for line in lines(source) {
        let accounts = if starts_with(line, SCHEME) {
            let batch = batch(&payload(line)?)?;
            let entry = seen.entry(batch.id).or_default();
            entry.0 = batch.size.max(1);
            // 같은 QR을 두 번 읽으면 두 번째는 건너뛴다.
            if !entry.1.insert(batch.index) {
                continue;
            }
            batch.accounts
        } else {
            match Totp::parse(line) {
                Ok(totp) => {
                    let title = totp.issuer().or(totp.account()).unwrap_or("2FA").to_owned();
                    let mut draft = Draft::login(&title);
                    if let Some(account) = totp.account() {
                        draft.set("username", account);
                    }
                    draft.set("otp", &totp.to_uri());
                    parsed.items.push(draft);
                    any = true;
                    continue;
                }
                Err(error) => {
                    parsed.skipped.push(Skipped {
                        title: "otpauth".into(),
                        reason: error.to_string(),
                    });
                    continue;
                }
            }
        };
        any = true;
        for account in &accounts {
            match draft(account) {
                Ok(draft) => parsed.items.push(draft),
                Err(reason) => parsed.skipped.push(Skipped {
                    title: label(account).0,
                    reason,
                }),
            }
        }
    }
    if !any {
        return Err(ImportError::NotThisFormat("otpauth-migration"));
    }
    for (size, indexes) in seen.values() {
        for index in (0..*size).filter(|i| !indexes.contains(i)) {
            parsed.skipped.push(Skipped {
                title: format!("QR {}/{size}", index + 1),
                reason: "not scanned yet".into(),
            });
        }
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;

    use super::{FORMAT, Source};

    fn field(out: &mut Vec<u8>, number: u8, bytes: &[u8]) {
        out.push(number << 3 | 2);
        out.push(u8::try_from(bytes.len()).unwrap_or(0));
        out.extend_from_slice(bytes);
    }

    fn number(out: &mut Vec<u8>, number: u8, value: u8) {
        out.push(number << 3);
        out.push(value);
    }

    fn account(secret: &[u8], name: &str, issuer: &str, algorithm: u8, digits: u8, kind: u8) -> Vec<u8> {
        let mut out = Vec::new();
        field(&mut out, 1, secret);
        field(&mut out, 2, name.as_bytes());
        field(&mut out, 3, issuer.as_bytes());
        number(&mut out, 4, algorithm);
        number(&mut out, 5, digits);
        number(&mut out, 6, kind);
        out
    }

    fn qr(accounts: &[Vec<u8>], size: u8, index: u8) -> String {
        let mut out = Vec::new();
        for a in accounts {
            field(&mut out, 1, a);
        }
        number(&mut out, 2, 1);
        number(&mut out, 3, size);
        number(&mut out, 4, index);
        number(&mut out, 5, 42);
        let data = STANDARD
            .encode(out)
            .replace('+', "%2B")
            .replace('/', "%2F")
            .replace('=', "%3D");
        format!("otpauth-migration://offline?data={data}")
    }

    fn source(text: &str) -> Source<'_> {
        Source {
            name: "qr.txt",
            bytes: text.as_bytes(),
            password: None,
        }
    }

    #[test]
    fn reads_every_account_from_the_qr() -> Result<(), crate::ImportError> {
        let text = qr(
            &[
                account(b"Hello!\xde\xad\xbe\xef", "octo@example.com", "GitHub", 1, 1, 2),
                account(b"0123456789", "Slack:me", "", 2, 2, 2),
                account(b"counter", "old", "Bank", 1, 1, 1),
            ],
            1,
            0,
        );
        assert!((FORMAT.detect)(&source(&text)));
        let parsed = (FORMAT.parse)(&source(&text))?;
        assert_eq!(parsed.items.len(), 2);
        let github = &parsed.items[0];
        assert_eq!(github.title, "GitHub");
        assert_eq!(github.fields["username"].expose(), "octo@example.com");
        assert_eq!(
            github.fields["otp"].expose(),
            "otpauth://totp/GitHub:octo%40example.com?secret=JBSWY3DPEHPK3PXP&issuer=GitHub&algorithm=SHA1&digits=6&period=30"
        );
        let slack = &parsed.items[1];
        assert_eq!(slack.title, "Slack");
        assert_eq!(slack.fields["username"].expose(), "me");
        assert!(slack.fields["otp"].expose().contains("algorithm=SHA256&digits=8"));
        assert_eq!(parsed.skipped.len(), 1);
        assert_eq!(parsed.skipped[0].title, "Bank");
        Ok(())
    }

    #[test]
    fn joins_several_qr_codes_and_names_the_missing_one() -> Result<(), crate::ImportError> {
        let a = qr(&[account(b"aaaaaaaaaa", "a", "A", 1, 1, 2)], 3, 0);
        let c = qr(&[account(b"cccccccccc", "c", "C", 1, 1, 2)], 3, 2);
        let text = format!("{a}\n{c}\n{a}\n");
        let parsed = (FORMAT.parse)(&source(&text))?;
        assert_eq!(parsed.items.len(), 2);
        assert_eq!(parsed.skipped.len(), 1);
        assert_eq!(parsed.skipped[0].title, "QR 2/3");
        Ok(())
    }

    #[test]
    fn plain_otpauth_lines_alone_are_not_this_format() {
        let text = "otpauth://totp/GitHub:octo?secret=JBSWY3DPEHPK3PXP\n";
        assert!(!(FORMAT.detect)(&source(text)));
        assert!(!(FORMAT.detect)(&source("hello")));
    }
}
