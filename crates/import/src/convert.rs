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

// "2024-02-29T12:00:00.000Z" 꼴의 UTC 시각을 밀리초로.
pub fn iso_ms(text: &str) -> Option<u64> {
    let (date, time) = text.split_once('T')?;
    let mut parts = date.split('-').map(|p| p.parse::<i64>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    let time = time.trim_end_matches('Z');
    let (hms, fraction) = time.split_once('.').unwrap_or((time, "0"));
    let mut clock = hms.split(':').map(|p| p.parse::<i64>().ok());
    let (hour, minute, second) = (clock.next()??, clock.next()??, clock.next()??);
    let millis: i64 = format!("{:0<3}", &fraction[..fraction.len().min(3)])
        .parse()
        .ok()?;
    let seconds = days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second;
    u64::try_from(seconds * 1000 + millis).ok()
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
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

// RFC 4180 CSV. 따옴표 안의 줄바꿈과 ""를 처리한다. 첫 줄은 머리글.
pub fn csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c != '"' {
                cell.push(c);
            } else if chars.peek() == Some(&'"') {
                cell.push('"');
                chars.next();
            } else {
                quoted = false;
            }
            continue;
        }
        match c {
            '"' if cell.is_empty() => quoted = true,
            ',' => row.push(std::mem::take(&mut cell)),
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                row.push(std::mem::take(&mut cell));
                if row.iter().any(|c| !c.is_empty()) {
                    rows.push(std::mem::take(&mut row));
                }
                row.clear();
            }
            c => cell.push(c),
        }
    }
    row.push(cell);
    if row.iter().any(|c| !c.is_empty()) {
        rows.push(row);
    }
    rows
}

// 머리글 이름(대소문자 무시)으로 칸을 찾는 표. 값이 들어 있어 Debug는 머리글만 보인다.
pub struct Table {
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl std::fmt::Debug for Table {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Table")
            .field("header", &self.header)
            .finish_non_exhaustive()
    }
}

impl Table {
    pub fn parse(text: &str) -> Option<Self> {
        let mut rows = csv(text);
        if rows.is_empty() {
            return None;
        }
        let header = rows
            .remove(0)
            .into_iter()
            .map(|h| h.trim().to_lowercase())
            .collect();
        Some(Self { header, rows })
    }

    pub fn has(&self, names: &[&str]) -> bool {
        names.iter().all(|n| self.header.iter().any(|h| h == n))
    }

    pub fn get<'a>(&self, row: &'a [String], name: &str) -> &'a str {
        self.header
            .iter()
            .position(|h| h == name)
            .and_then(|i| row.get(i))
            .map_or("", |s| s.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::{csv, date, full_name, month_year};

    #[test]
    fn reads_quoted_csv() {
        let rows = csv("a,b,c\r\n\"x, y\",\"say \"\"hi\"\"\",\"two\nlines\"\n\n1,,3");
        assert_eq!(
            rows,
            [
                vec!["a", "b", "c"],
                vec!["x, y", "say \"hi\"", "two\nlines"],
                vec!["1", "", "3"]
            ]
        );
    }

    #[test]
    fn converts_dates_and_names() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(1_709_164_800), "2024-02-29");
        assert_eq!(date(-86_400), "1969-12-31");
        assert_eq!(month_year(202_703), "2027-03");
        assert_eq!(super::iso_ms("2024-02-29T12:00:00.000Z"), Some(1_709_208_000_000));
        assert_eq!(super::iso_ms("1970-01-01T00:00:01Z"), Some(1000));
        assert!(full_name("홍길동").contains("\"family\":\"홍\""));
        assert!(full_name("Gildong Hong").contains("\"familyLatin\":\"Hong\""));
    }
}
