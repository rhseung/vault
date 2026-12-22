use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use vault_macros::query;

use super::layout;
use crate::import::draft::host;
use crate::model::{Item, ItemId, RecoveryCodes, State};
use crate::registry::{Caller, Env, FieldKind, OpError};

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct Input {
    // Pwned Passwords 범위 응답(`SUFFIX:COUNT` 줄). 키는 SHA-1 앞 다섯 글자다.
    // 호출자가 breach_prefixes로 받은 접두사만 조회해 넘긴다. 비밀번호 자체는 밖으로 나가지 않는다.
    #[serde(default)]
    pub ranges: BTreeMap<String, String>,
    pub expiring_days: Option<u32>,
    // 유출 사고가 알려진 사이트(HIBP breaches 목록). 사고 날짜보다 비밀번호가 오래됐으면 바꾸라고 알린다.
    #[serde(default)]
    pub site_breaches: Vec<SiteBreach>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SiteBreach {
    pub domain: String,
    /// `YYYY-MM-DD`
    pub date: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub issues: Vec<Issue>,
    pub counts: BTreeMap<String, usize>,
    // 사람 호출자에게만 준다. 에이전트는 값의 해시 조각도 받지 않는다.
    pub breach_prefixes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Problem {
    Breached,
    Reused,
    Weak,
    TwoFactor,
    RecoveryCodes,
    Expiring,
    Expired,
    SiteBreach,
    Passkey,
    Insecure,
    Duplicate,
}

impl Problem {
    fn key(&self) -> &'static str {
        match self {
            Self::Breached => "breached",
            Self::Reused => "reused",
            Self::Weak => "weak",
            Self::TwoFactor => "two-factor",
            Self::RecoveryCodes => "recovery-codes",
            Self::Expiring => "expiring",
            Self::Expired => "expired",
            Self::SiteBreach => "site-breach",
            Self::Passkey => "passkey",
            Self::Insecure => "insecure",
            Self::Duplicate => "duplicate",
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Issue {
    pub item: ItemId,
    pub title: String,
    #[serde(rename = "type")]
    pub item_type: String,
    pub problem: Problem,
    pub field: Option<String>,
    // 같은 비밀번호를 쓰는 항목 수, 남은 복구 코드 수, 만료일처럼 값이 아닌 덧붙임.
    pub detail: Option<String>,
}

const MIN_LENGTH: usize = 8;
const RECOVERY_LOW: usize = 2;
const EXPIRING_DAYS: u32 = 60;

#[query(
    id = "item.health",
    summary = "Find weak, reused and breached passwords, missing 2FA, low recovery codes and expiring items",
    access = "read"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Output, OpError> {
    let items: Vec<&Item> = state
        .items()
        .filter(|item| item.trashed_ms.is_none() && !item.draft)
        .collect();
    let mut reuse: BTreeMap<&str, usize> = BTreeMap::new();
    let mut accounts: BTreeMap<(String, &str), usize> = BTreeMap::new();
    for item in &items {
        for (_, password) in passwords(item) {
            *reuse.entry(password).or_default() += 1;
        }
        if let Some(account) = account(item) {
            *accounts.entry(account).or_default() += 1;
        }
    }
    let today = days(env.now_ms);
    let window = i64::from(input.expiring_days.unwrap_or(EXPIRING_DAYS));
    let mut issues = Vec::new();
    let mut prefixes = BTreeSet::new();
    for item in &items {
        let issue = |problem: Problem, field: Option<&str>, detail: Option<String>| Issue {
            item: item.id.clone(),
            title: item.title.clone(),
            item_type: item.item_type.clone(),
            problem,
            field: field.map(str::to_owned),
            detail,
        };
        for (field, password) in passwords(item) {
            let hash = sha1_hex(password);
            prefixes.insert(hash[..5].to_owned());
            if breached(&hash, &input.ranges) {
                issues.push(issue(Problem::Breached, Some(field), None));
            }
            let shared = reuse.get(password).copied().unwrap_or_default();
            if shared > 1 {
                issues.push(issue(Problem::Reused, Some(field), Some(shared.to_string())));
            }
            if weak(password) {
                issues.push(issue(Problem::Weak, Some(field), None));
            }
        }
        if let Some(site) = missing_two_factor(item) {
            issues.push(issue(Problem::TwoFactor, None, Some(site)));
        }
        if let Some(site) = passkey_available(item) {
            issues.push(issue(Problem::Passkey, None, Some(site)));
        }
        if let Some(date) = stale_after_breach(item, &input.site_breaches) {
            issues.push(issue(Problem::SiteBreach, Some("password"), Some(date)));
        }
        let shared = account(item)
            .and_then(|a| accounts.get(&a))
            .copied()
            .unwrap_or_default();
        if shared > 1 {
            issues.push(issue(Problem::Duplicate, None, Some(shared.to_string())));
        }
        for (field, kind, value) in fields(item) {
            match kind {
                FieldKind::RecoveryCodes => {
                    let codes = RecoveryCodes::from_value(value);
                    if !codes.0.is_empty() && codes.remaining() <= RECOVERY_LOW {
                        let left = codes.remaining().to_string();
                        issues.push(issue(Problem::RecoveryCodes, Some(field), Some(left)));
                    }
                }
                FieldKind::Url if insecure(value) => {
                    issues.push(issue(Problem::Insecure, Some(field), Some(host(value))));
                }
                FieldKind::Date | FieldKind::MonthYear if is_expiry(field) => {
                    if let Some(end) = expiry_day(value) {
                        let left = end - today;
                        if left < 0 {
                            issues.push(issue(Problem::Expired, Some(field), Some(value.to_owned())));
                        } else if left <= window {
                            issues.push(issue(Problem::Expiring, Some(field), Some(value.to_owned())));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let mut counts = BTreeMap::new();
    for issue in &issues {
        *counts.entry(issue.problem.key().to_owned()).or_default() += 1;
    }
    Ok(Output {
        issues,
        counts,
        breach_prefixes: if env.caller == Caller::Human {
            prefixes.into_iter().collect()
        } else {
            Vec::new()
        },
    })
}

// 짧거나 한 종류 문자만 쓴 짧은 비밀번호. 생성기가 만든 값은 여기 걸리지 않는다.
pub fn weak(password: &str) -> bool {
    let length = password.chars().count();
    if length < MIN_LENGTH {
        return true;
    }
    let classes = [
        password.chars().any(|c| c.is_ascii_lowercase()),
        password.chars().any(|c| c.is_ascii_uppercase()),
        password.chars().any(|c| c.is_ascii_digit()),
        password.chars().any(|c| !c.is_ascii_alphanumeric()),
    ]
    .iter()
    .filter(|has| **has)
    .count();
    classes <= 1 && length < 12
}

fn fields(item: &Item) -> Vec<(&str, FieldKind, &str)> {
    let Ok(spec) = layout::spec(item) else {
        return Vec::new();
    };
    layout::ordered(item, spec)
        .into_iter()
        .filter(|f| !f.field.value.expose().is_empty())
        .map(|f| (f.id, f.kind, f.field.value.expose()))
        .collect()
}

fn passwords(item: &Item) -> Vec<(&str, &str)> {
    fields(item)
        .into_iter()
        .filter(|(_, kind, _)| *kind == FieldKind::Password)
        .map(|(id, _, value)| (id, value))
        .collect()
}

fn missing_two_factor(item: &Item) -> Option<String> {
    let fields = fields(item);
    if item.item_type != "login" || fields.iter().any(|(_, kind, _)| *kind == FieldKind::Totp) {
        return None;
    }
    let site = fields
        .iter()
        .filter(|(_, kind, _)| *kind == FieldKind::Url)
        .map(|(_, _, url)| host(url))
        .find(|h| supports_two_factor(h))?;
    Some(site)
}

fn hosts(item: &Item) -> Vec<String> {
    fields(item)
        .iter()
        .filter(|(_, kind, _)| *kind == FieldKind::Url)
        .map(|(_, _, url)| host(url))
        .filter(|h| !h.is_empty())
        .collect()
}

fn passkey_available(item: &Item) -> Option<String> {
    let fields = fields(item);
    if item.item_type != "login" || fields.iter().any(|(_, kind, _)| *kind == FieldKind::Passkey) {
        return None;
    }
    hosts(item).into_iter().find(|h| on_list(h, passkey_sites()))
}

// 같은 사이트, 같은 아이디의 로그인이 둘 이상이면 하나는 옛 사본일 가능성이 크다.
fn account(item: &Item) -> Option<(String, &str)> {
    if item.item_type != "login" {
        return None;
    }
    let username = fields(item)
        .into_iter()
        .find(|(id, _, _)| *id == "username")
        .map(|(_, _, value)| value)?;
    Some((hosts(item).into_iter().next()?, username))
}

fn stale_after_breach(item: &Item, breaches: &[SiteBreach]) -> Option<String> {
    let (field, _) = passwords(item).into_iter().next()?;
    let changed = item
        .stamps
        .get(&crate::model::stamp::field(field, "value"))
        .map_or(item.updated_ms, |s| s.at.ms);
    let changed_day = days(changed);
    let sites = hosts(item);
    breaches
        .iter()
        .filter(|b| {
            sites
                .iter()
                .any(|h| h == &b.domain || h.ends_with(&format!(".{}", b.domain)))
        })
        .filter(|b| expiry_day(&b.date).is_some_and(|day| changed_day < day))
        .map(|b| b.date.clone())
        .max()
}

// 로컬 주소는 http여도 밖으로 나가지 않는다.
fn insecure(url: &str) -> bool {
    let Some(rest) = url.trim().strip_prefix("http://") else {
        return false;
    };
    let host = rest
        .split(['/', ':', '?', '#'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    !(host == "localhost"
        || [".local", ".localhost"]
            .iter()
            .any(|suffix| host.ends_with(suffix))
        || host.starts_with("127.")
        || host.starts_with("10.")
        || host.starts_with("192.168.")
        || host.is_empty())
}

fn supports_two_factor(host: &str) -> bool {
    on_list(host, two_factor_sites())
}

fn on_list(host: &str, sites: &[String]) -> bool {
    sites
        .iter()
        .any(|site| host == site || host.ends_with(&format!(".{site}")))
}

#[derive(Deserialize)]
struct Catalog {
    sites: Vec<String>,
}

fn two_factor_sites() -> &'static [String] {
    static SITES: OnceLock<Vec<String>> = OnceLock::new();
    SITES.get_or_init(|| {
        toml::from_str::<Catalog>(include_str!("../../../../catalog/two-factor.toml"))
            .map_or_else(|_| Vec::new(), |c| c.sites)
    })
}

fn passkey_sites() -> &'static [String] {
    static SITES: OnceLock<Vec<String>> = OnceLock::new();
    SITES.get_or_init(|| {
        toml::from_str::<Catalog>(include_str!("../../../../catalog/passkeys.toml"))
            .map_or_else(|_| Vec::new(), |c| c.sites)
    })
}

// 만료일 칸이 여럿이면 가장 이른 날. 1970-01-01부터 센 날 수.
pub fn expires(item: &Item) -> Option<i64> {
    fields(item)
        .into_iter()
        .filter(|(field, kind, _)| matches!(kind, FieldKind::Date | FieldKind::MonthYear) && is_expiry(field))
        .filter_map(|(_, _, value)| expiry_day(value))
        .min()
}

fn is_expiry(field: &str) -> bool {
    field.contains("expir")
}

fn sha1_hex(password: &str) -> String {
    data_encoding::HEXUPPER.encode(&Sha1::digest(password.as_bytes()))
}

fn breached(hash: &str, ranges: &BTreeMap<String, String>) -> bool {
    let (prefix, suffix) = hash.split_at(5);
    ranges.get(prefix).is_some_and(|body| {
        body.lines().any(|line| {
            let (candidate, count) = line.trim().split_once(':').unwrap_or((line.trim(), "1"));
            // 응답 덧붙이기(Add-Padding)로 섞인 가짜 줄은 횟수가 0이다.
            candidate.eq_ignore_ascii_case(suffix) && count.trim() != "0"
        })
    })
}

pub fn days(ms: u64) -> i64 {
    i64::try_from(ms / 86_400_000).unwrap_or(i64::MAX)
}

// 만료일 칸은 "2027-03-31", "2027-03", "03/27", "03/2027"으로 들어온다. 월만 있으면 그 달 마지막 날까지 쓴다.
pub(crate) fn expiry_day(value: &str) -> Option<i64> {
    let value = value.trim();
    let parts: Vec<&str> = value.split(['-', '/', '.']).collect();
    let number = |s: &str| s.trim().parse::<i64>().ok();
    let (year, month, day) = match parts.as_slice() {
        [y, m, d] if y.len() == 4 => (number(y)?, number(m)?, Some(number(d)?)),
        [y, m] if y.len() == 4 => (number(y)?, number(m)?, None),
        [m, y] if y.len() == 2 => (2000 + number(y)?, number(m)?, None),
        [m, y] if y.len() == 4 => (number(y)?, number(m)?, None),
        _ => return None,
    };
    if !(1..=12).contains(&month) {
        return None;
    }
    Some(match day {
        Some(day) => civil(year, month, day),
        None if month == 12 => civil(year + 1, 1, 1) - 1,
        None => civil(year, month + 1, 1) - 1,
    })
}

// 1970-01-01부터 센 날 수. Howard Hinnant의 days_from_civil.
fn civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::{Value, json};

    use super::{civil, expiry_day, sha1_hex, weak};
    use crate::items::test_support::apply;
    use crate::model::State;

    fn problems(report: &Value, title: &str) -> Vec<String> {
        report["issues"].as_array().map_or_default(|issues| {
            issues
                .iter()
                .filter(|i| i["title"] == title)
                .filter_map(|i| i["problem"].as_str().map(str::to_owned))
                .collect()
        })
    }

    #[test]
    fn counts_days_like_the_calendar() {
        assert_eq!(civil(1970, 1, 1), 0);
        assert_eq!(civil(2000, 3, 1), 11_017);
        assert_eq!(expiry_day("12/26"), Some(civil(2026, 12, 31)));
        assert_eq!(expiry_day("2027-02"), Some(civil(2027, 2, 28)));
        assert_eq!(expiry_day("2027-03-31"), Some(civil(2027, 3, 31)));
        assert_eq!(expiry_day("soon"), None);
    }

    #[test]
    fn calls_short_and_single_class_passwords_weak() {
        assert!(weak("short"));
        assert!(weak("12345678"));
        assert!(!weak("correct-horse-battery"));
        assert!(!weak("Xk9-pQ2z"));
    }

    #[test]
    fn reports_every_kind_of_problem_without_values() {
        let mut state = State::default();
        let create = &crate::items::create::SPEC;
        let logins = [
            ("GitHub", "same-long-password", "https://github.com", ""),
            (
                "Stripe",
                "same-long-password",
                "https://dashboard.stripe.com",
                "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP",
            ),
            ("Blog", "short", "https://blog.example.test", ""),
        ];
        for (title, password, website, otp) in logins {
            let fields = json!({ "password": password, "website": website, "otp": otp });
            apply(
                &mut state,
                create,
                json!({ "type": "login", "title": title, "fields": fields }),
            );
        }
        let card = json!({ "type": "card", "title": "카드", "fields": { "expiry": "1970-02" } });
        apply(&mut state, create, card);

        let hash = sha1_hex("same-long-password");
        let ranges = BTreeMap::from([(
            hash[..5].to_owned(),
            format!("{}:42\r\n0000000000000000000000000000000000A:0", &hash[5..]),
        )]);
        let report = apply(&mut state, &super::SPEC, json!({ "ranges": ranges })).unwrap_or_default();

        assert_eq!(
            problems(&report, "GitHub"),
            ["breached", "reused", "two-factor", "passkey"]
        );
        assert_eq!(problems(&report, "Stripe"), ["breached", "reused", "passkey"]);
        assert_eq!(problems(&report, "Blog"), ["weak"]);
        assert_eq!(problems(&report, "카드"), ["expiring"]);
        assert_eq!(report["counts"]["reused"], 2);
        assert!(!report.to_string().contains("same-long-password"));
        assert!(
            report["breach_prefixes"]
                .as_array()
                .is_some_and(|p| p.iter().any(|x| x == &hash[..5]))
        );
    }

    #[test]
    fn flags_plain_http_copies_and_passwords_older_than_a_breach() {
        let mut state = State::default();
        let create = &crate::items::create::SPEC;
        let logins = [
            ("Router", "octo", "http://192.168.0.1"),
            ("Forum", "octo", "http://forum.example.test/login"),
            ("Forum copy", "octo", "https://forum.example.test"),
            ("Shop", "octo", "https://shop.example.test"),
            ("Shop old", "octo", "https://www.shop.example.test"),
        ];
        for (title, username, website) in logins {
            let fields = json!({ "username": username, "password": "Long-enough-9", "website": website });
            apply(
                &mut state,
                create,
                json!({ "type": "login", "title": title, "fields": fields }),
            );
        }
        let breaches = json!([{ "domain": "shop.example.test", "date": "1970-01-02" }]);
        let report =
            apply(&mut state, &super::SPEC, json!({ "site_breaches": breaches })).unwrap_or_default();

        assert!(!problems(&report, "Router").contains(&"insecure".to_owned()));
        assert!(problems(&report, "Forum").contains(&"insecure".to_owned()));
        assert!(problems(&report, "Shop").contains(&"site-breach".to_owned()));
        assert!(problems(&report, "Shop old").contains(&"site-breach".to_owned()));
        assert!(problems(&report, "Forum copy").contains(&"duplicate".to_owned()));
        assert!(!problems(&report, "Router").contains(&"duplicate".to_owned()));
    }
}
