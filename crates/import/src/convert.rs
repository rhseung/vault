use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::json;
use vault_core::model::{PersonName, PostalAddress};

// CloudKit 레코드는 1 MB까지라 아이템 하나에 넣는 첨부는 이만큼으로 막는다.
pub const MAX_INLINE_FILE: usize = 512 * 1024;

pub fn date(unix_seconds: i64) -> String {
    let days = unix_seconds.div_euclid(86_400);
    let (y, m, d) = civil(days);
    format!("{y:04}-{m:02}-{d:02}")
}

// Howard Hinnant의 days_from_civil 역함수.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = u32::try_from(doy - (153 * mp + 2) / 5 + 1).unwrap_or(1);
    let m = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

pub fn month_year(yyyymm: i64) -> String {
    format!("{:04}-{:02}", yyyymm / 100, yyyymm % 100)
}

pub fn has_hangul(text: &str) -> bool {
    text.chars().any(|c| ('\u{AC00}'..='\u{D7A3}').contains(&c))
}

pub fn name(given: &str, family: &str) -> String {
    let (given, family) = (given.trim(), family.trim());
    if given.is_empty() && family.is_empty() {
        return String::new();
    }
    let mut name = PersonName::default();
    if has_hangul(given) || has_hangul(family) {
        family.clone_into(&mut name.family);
        given.clone_into(&mut name.given);
    } else {
        family.clone_into(&mut name.family_latin);
        given.clone_into(&mut name.given_latin);
    }
    name.to_value()
}

// "홍길동"은 첫 글자를 성으로, "Gildong Hong"은 마지막 낱말을 성으로 본다.
pub fn full_name(full: &str) -> String {
    let full = full.trim();
    if has_hangul(full) && !full.contains(' ') {
        let mut chars = full.chars();
        let family: String = chars.next().into_iter().collect();
        return name(chars.as_str(), &family);
    }
    match full.rsplit_once(' ') {
        Some((given, family)) => name(given, family),
        None => name(full, ""),
    }
}

#[derive(Debug)]
pub struct Address<'a> {
    pub street: &'a str,
    pub city: &'a str,
    pub region: &'a str,
    pub postal_code: &'a str,
    pub country: &'a str,
}

pub fn address(parts: &Address<'_>) -> String {
    if [parts.street, parts.city, parts.region, parts.postal_code]
        .iter()
        .all(|p| p.trim().is_empty())
    {
        return String::new();
    }
    let mut address = PostalAddress {
        country: if parts.country.trim().is_empty() {
            if has_hangul(parts.street) {
                "KR".into()
            } else {
                String::new()
            }
        } else {
            parts.country.trim().to_ascii_uppercase()
        },
        postal_code: parts.postal_code.trim().to_owned(),
        ..PostalAddress::default()
    };
    if address.is_korean() {
        parts.street.trim().clone_into(&mut address.road);
    } else {
        let (line1, line2) = parts.street.split_once('\n').unwrap_or((parts.street, ""));
        line1.trim().clone_into(&mut address.line1);
        line2.trim().clone_into(&mut address.line2);
        parts.city.trim().clone_into(&mut address.city);
        parts.region.trim().clone_into(&mut address.region);
    }
    address.to_value()
}

pub fn file(name: &str, bytes: &[u8]) -> Option<String> {
    (bytes.len() <= MAX_INLINE_FILE)
        .then(|| json!({ "name": name, "size": bytes.len(), "data": STANDARD.encode(bytes) }).to_string())
}

#[cfg(test)]
mod tests {
    use super::{date, full_name, month_year};

    #[test]
    fn converts_dates_and_names() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(1_709_164_800), "2024-02-29");
        assert_eq!(date(-86_400), "1969-12-31");
        assert_eq!(month_year(202_703), "2027-03");
        assert!(full_name("홍길동").contains("\"family\":\"홍\""));
        assert!(full_name("Gildong Hong").contains("\"familyLatin\":\"Hong\""));
    }
}
