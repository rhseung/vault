use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;
use std::sync::OnceLock;

use serde::Deserialize;
use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UrlMatch {
    #[default]
    Domain,
    Host,
    Exact,
    Regex,
    Never,
}

impl FromStr for UrlMatch {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, ()> {
        match s {
            "domain" => Ok(Self::Domain),
            "host" => Ok(Self::Host),
            "exact" => Ok(Self::Exact),
            "regex" => Ok(Self::Regex),
            "never" => Ok(Self::Never),
            _ => Err(()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    Web(Url),
    App(String),
}

const APP: &str = "app://";

// 저장된 주소는 "github.com"처럼 스킴 없이 적힌 것이 많아 https로 본다.
fn target(raw: &str) -> Option<Target> {
    let raw = raw.trim();
    if let Some(bundle) = raw
        .get(..APP.len())
        .filter(|p| p.eq_ignore_ascii_case(APP))
        .map(|_| &raw[APP.len()..])
    {
        return (!bundle.is_empty()).then(|| Target::App(bundle.to_ascii_lowercase()));
    }
    let url = Url::parse(raw)
        .ok()
        .filter(Url::has_host)
        .or_else(|| Url::parse(&format!("https://{raw}")).ok())?;
    url.host_str()?;
    Some(Target::Web(url))
}

// IP 주소는 등록 도메인이 없어 호스트 전체로 본다. psl은 192.168.0.1을 0.1로 줄인다.
fn is_ip(host: &str) -> bool {
    host.trim_matches(['[', ']']).parse::<std::net::IpAddr>().is_ok()
}

fn registrable(host: &str) -> &str {
    if is_ip(host) {
        return host;
    }
    psl::domain_str(host).unwrap_or(host)
}

// www.만 다른 같은 호스트. 이 PR 전 저장은 www.를 떼고 적어서 저장할 때는 같은 사이트로 본다.
pub fn same_host_ignoring_www(saved: &str, page: &str) -> bool {
    web_hosts(saved, page).is_some_and(|(a, b)| a == b)
}

// 페이지가 저장한 호스트의 하위 도메인(naver.com으로 저장하고 nid.naver.com에서 로그인). 같은 사이트의 로그인으로 본다.
pub fn page_under_saved_host(saved: &str, page: &str) -> bool {
    web_hosts(saved, page)
        .is_some_and(|(a, b)| b.strip_suffix(a.as_str()).is_some_and(|rest| rest.ends_with('.')))
}

fn web_hosts(saved: &str, page: &str) -> Option<(String, String)> {
    let host = |raw: &str| match target(raw)? {
        Target::Web(u) => u
            .host_str()
            .map(str::to_ascii_lowercase)
            .map(|h| h.strip_prefix("www.").map_or_else(|| h.clone(), str::to_owned)),
        Target::App(_) => None,
    };
    Some((host(saved)?, host(page)?))
}

#[derive(Deserialize)]
#[serde(untagged)]
enum SharedRule {
    Shared { shared: Vec<String> },
    Moved { from: Vec<String>, to: Vec<String> },
}

// 한 회사가 여러 도메인에서 같은 계정을 쓰는 경우. Apple password-manager-resources 목록을 따른다.
// 목록에는 id.atlassian.com처럼 하위 도메인으로 적힌 것도 있어 원문 그대로 두고, 비교할 때 점 경계 접미사로 맞춘다.
fn shared_pairs() -> &'static BTreeMap<String, BTreeSet<String>> {
    static PAIRS: OnceLock<BTreeMap<String, BTreeSet<String>>> = OnceLock::new();
    PAIRS.get_or_init(|| {
        let rules: Vec<SharedRule> = serde_json::from_str(include_str!(
            "../../../catalog/password-rules/shared-credentials.json"
        ))
        .unwrap_or_default();
        let mut pairs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for rule in rules {
            let (saved, pages) = match rule {
                SharedRule::Shared { shared } => (shared.clone(), shared),
                SharedRule::Moved { from, to } => (from, to),
            };
            for a in &saved {
                for b in &pages {
                    if a != b {
                        pairs
                            .entry(a.to_ascii_lowercase())
                            .or_default()
                            .insert(b.to_ascii_lowercase());
                    }
                }
            }
        }
        pairs
    })
}

fn suffixes(host: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(host), |h| h.split_once('.').map(|(_, rest)| rest)).filter(|h| h.contains('.'))
}

fn shares_credentials(saved: &str, page: &str) -> bool {
    let (saved, page) = (saved.to_ascii_lowercase(), page.to_ascii_lowercase());
    let pairs = shared_pairs();
    suffixes(&saved).any(|a| {
        pairs
            .get(a)
            .is_some_and(|pages| suffixes(&page).any(|b| pages.contains(b)))
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Strength {
    Domain,
    Host,
    Exact,
}

pub fn strength(saved: &str, mode: UrlMatch, page: &str) -> Option<Strength> {
    if mode == UrlMatch::Never {
        return None;
    }
    if mode == UrlMatch::Regex {
        let re = regex_lite::Regex::new(saved).ok()?;
        return re.is_match(page).then_some(Strength::Exact);
    }
    match (target(saved)?, target(page)?) {
        (Target::App(a), Target::App(b)) => (a == b).then_some(Strength::Exact),
        (Target::Web(s), Target::Web(p)) => {
            let (sh, ph) = (s.host_str()?, p.host_str()?);
            let same_host =
                sh.eq_ignore_ascii_case(ph) && s.port_or_known_default() == p.port_or_known_default();
            let exact = same_host
                && s.path().trim_end_matches('/') == p.path().trim_end_matches('/')
                && s.query() == p.query();
            match mode {
                UrlMatch::Exact => exact.then_some(Strength::Exact),
                UrlMatch::Host => same_host.then_some(if exact { Strength::Exact } else { Strength::Host }),
                _ if exact => Some(Strength::Exact),
                _ if same_host => Some(Strength::Host),
                _ => (registrable(sh).eq_ignore_ascii_case(registrable(ph)) || shares_credentials(sh, ph))
                    .then_some(Strength::Domain),
            }
        }
        _ => None,
    }
}

pub fn matches(saved: &str, mode: UrlMatch, page: &str) -> bool {
    strength(saved, mode, page).is_some()
}

#[derive(Debug, Clone, Copy)]
pub struct Entry<'a> {
    pub id: &'a str,
    pub urls: &'a [(&'a str, UrlMatch)],
    pub last_used_ms: u64,
}

// 주소가 더 정확히 맞는 아이템을 먼저, 같으면 최근에 쓴 것을 먼저 보여 준다.
pub fn rank<'a>(entries: &[Entry<'a>], page: &str) -> Vec<&'a str> {
    let mut found: Vec<(Strength, u64, &'a str)> = entries
        .iter()
        .filter_map(|e| {
            let best = e
                .urls
                .iter()
                .filter_map(|(url, mode)| strength(url, *mode, page))
                .max()?;
            Some((best, e.last_used_ms, e.id))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.cmp(b.2)));
    found.into_iter().map(|(_, _, id)| id).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resemblance {
    Homoglyph,
    Typo,
    Embedded,
    OtherSuffix,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lookalike {
    pub imitates: String,
    pub resemblance: Resemblance,
}

fn core_label(domain: &str) -> &str {
    let suffix = psl::suffix_str(domain).unwrap_or("");
    domain
        .strip_suffix(suffix)
        .map_or(domain, |rest| rest.trim_end_matches('.'))
}

// 퓨니코드를 풀고 모양이 비슷한 글자(키릴 문자, 숫자 0과 1, rn과 m)를 라틴 글자 하나로 모아 비교한다.
fn skeleton(label: &str) -> String {
    let (unicode, _) = idna::domain_to_unicode(label);
    let mapped: String = unicode
        .chars()
        .map(|c| match c {
            'а' | 'ɑ' | 'α' => 'a',
            'е' | 'ё' => 'e',
            'о' | 'ο' | '0' => 'o',
            'р' | 'ρ' => 'p',
            'с' | 'ϲ' => 'c',
            'х' => 'x',
            'у' => 'y',
            'і' | 'ı' => 'i',
            '1' | 'ӏ' => 'l',
            'ѕ' => 's',
            'ԁ' => 'd',
            'ɡ' => 'g',
            'һ' => 'h',
            'ј' => 'j',
            'ԛ' => 'q',
            'ԝ' => 'w',
            _ => c.to_ascii_lowercase(),
        })
        .collect();
    mapped.replace("rn", "m").replace("vv", "w").replace('-', "")
}

fn one_edit_apart(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a == b {
        return false;
    }
    let (short, long) = if a.len() <= b.len() { (&a, &b) } else { (&b, &a) };
    match long.len() - short.len() {
        0 => {
            let diff: Vec<usize> = (0..a.len()).filter(|&i| a[i] != b[i]).collect();
            diff.len() == 1
                || (diff.len() == 2
                    && diff[1] == diff[0] + 1
                    && a[diff[0]] == b[diff[1]]
                    && a[diff[1]] == b[diff[0]])
        }
        1 => {
            let i = (0..short.len())
                .find(|&i| short[i] != long[i])
                .unwrap_or(short.len());
            short[i..] == long[i + 1..]
        }
        _ => false,
    }
}

// 저장한 도메인과 다르지만 닮은 도메인에서는 채우지 않고 경고한다. 같은 도메인이면 닮은 것이 아니다.
pub fn lookalike<'a>(page: &str, saved: impl IntoIterator<Item = &'a str>) -> Option<Lookalike> {
    let Some(Target::Web(page)) = target(page) else {
        return None;
    };
    let page_host = page.host_str()?.to_ascii_lowercase();
    // 주소가 숫자뿐이면 닮은 이름이라는 개념이 없다. 192.168.0.1과 .2는 다른 기기일 뿐이다.
    if is_ip(&page_host) {
        return None;
    }
    let page_domain = registrable(&page_host).to_owned();
    let page_core = core_label(&page_domain);
    let page_skeleton = skeleton(page_core);
    let hosts: Vec<String> = saved
        .into_iter()
        .filter_map(|s| match target(s)? {
            Target::Web(u) => u.host_str().map(str::to_ascii_lowercase),
            Target::App(_) => None,
        })
        .collect();
    if hosts.iter().any(|h| shares_credentials(h, &page_host)) {
        return None;
    }
    let mut domains: Vec<String> = hosts
        .iter()
        .filter(|h| !is_ip(h))
        .map(|h| registrable(h).to_owned())
        .collect();
    domains.sort();
    domains.dedup();
    if domains.contains(&page_domain) {
        return None;
    }
    domains.into_iter().find_map(|domain| {
        let core = core_label(&domain);
        let resemblance = if core.chars().count() < 3 {
            return None;
        } else if core == page_core {
            Resemblance::OtherSuffix
        } else if skeleton(core) == page_skeleton {
            Resemblance::Homoglyph
        } else if core.chars().count() >= 5 && one_edit_apart(core, page_core) {
            Resemblance::Typo
        } else if core.chars().count() >= 4
            && (page_host.split('.').any(|label| label == core)
                || page_core.split('-').any(|part| part == core))
        {
            Resemblance::Embedded
        } else {
            return None;
        };
        Some(Lookalike {
            imitates: domain.clone(),
            resemblance,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::{Entry, Lookalike, Resemblance, Strength, UrlMatch, lookalike, matches, rank, strength};

    #[test]
    fn base_domain_matches_subdomains() {
        assert!(matches(
            "github.com",
            UrlMatch::Domain,
            "https://gist.github.com/new"
        ));
        assert!(matches(
            "https://www.gov.kr",
            UrlMatch::Domain,
            "https://plus.gov.kr/login"
        ));
        assert!(!matches(
            "https://a.gist.ac.kr",
            UrlMatch::Domain,
            "https://b.ac.kr"
        ));
        assert!(!matches("github.com", UrlMatch::Domain, "https://github.io"));
    }

    #[test]
    fn host_and_exact_are_stricter() {
        assert!(!matches(
            "https://gist.github.com",
            UrlMatch::Host,
            "https://github.com"
        ));
        assert!(matches(
            "https://github.com",
            UrlMatch::Host,
            "https://github.com:443/login"
        ));
        assert!(!matches(
            "http://localhost:3000",
            UrlMatch::Host,
            "http://localhost:5173"
        ));
        assert!(matches(
            "https://example.com/login/",
            UrlMatch::Exact,
            "https://example.com/login"
        ));
        assert!(!matches(
            "https://example.com/login",
            UrlMatch::Exact,
            "https://example.com/join"
        ));
    }

    #[test]
    fn ip_hosts_match_only_themselves() {
        assert_eq!(lookalike("http://192.168.0.2", ["http://192.168.0.1"]), None);
        assert_eq!(lookalike("https://example.com", ["http://192.168.0.1"]), None);
        assert!(!matches(
            "http://192.168.0.1",
            UrlMatch::Domain,
            "http://10.0.0.1"
        ));
        assert!(matches(
            "http://192.168.0.1",
            UrlMatch::Domain,
            "http://192.168.0.1/login"
        ));
        assert!(!matches(
            "http://[::1]:8080",
            UrlMatch::Domain,
            "http://[::2]:8080"
        ));
    }

    #[test]
    fn shared_credential_domains_count_as_the_same_site() {
        assert_eq!(
            strength(
                "https://themeforest.net",
                UrlMatch::Domain,
                "https://account.envato.com/sign_in"
            ),
            Some(Strength::Domain)
        );
        assert!(!matches("themeforest.net", UrlMatch::Host, "https://envato.com"));
        assert!(matches(
            "trello.com",
            UrlMatch::Domain,
            "https://id.atlassian.com/login"
        ));
        assert!(!matches("trello.com", UrlMatch::Domain, "https://atlassian.com"));
    }

    #[test]
    fn regex_and_never() {
        assert!(matches(
            r"^https://(www\.)?naver\.com/",
            UrlMatch::Regex,
            "https://naver.com/x"
        ));
        assert!(!matches("[", UrlMatch::Regex, "https://naver.com"));
        assert!(!matches("naver.com", UrlMatch::Never, "https://naver.com"));
    }

    #[test]
    fn apps_match_by_bundle_id() {
        assert!(matches(
            "app://com.tinyspeck.slackmacgap",
            UrlMatch::Domain,
            "APP://com.tinyspeck.slackmacgap"
        ));
        assert!(!matches(
            "app://com.tinyspeck.slackmacgap",
            UrlMatch::Domain,
            "https://slack.com"
        ));
        assert_eq!(
            strength(
                "https://github.com/login",
                UrlMatch::Domain,
                "https://github.com/login"
            ),
            Some(Strength::Exact)
        );
    }

    #[test]
    fn ranks_closer_then_recent() {
        let a = [("github.com", UrlMatch::Domain)];
        let b = [("https://gist.github.com", UrlMatch::Host)];
        let c = [("github.com", UrlMatch::Domain)];
        let entries = [
            Entry {
                id: "old",
                urls: &a,
                last_used_ms: 1,
            },
            Entry {
                id: "host",
                urls: &b,
                last_used_ms: 0,
            },
            Entry {
                id: "recent",
                urls: &c,
                last_used_ms: 9,
            },
        ];
        assert_eq!(
            rank(&entries, "https://gist.github.com"),
            ["host", "recent", "old"]
        );
    }

    fn warn(page: &str, saved: &[&'static str]) -> Option<Resemblance> {
        lookalike(page, saved.iter().copied()).map(|l: Lookalike| l.resemblance)
    }

    #[test]
    fn catches_lookalike_domains() {
        assert_eq!(warn("https://www.airbnb.co.kr", &["airbnb.com"]), None);
        assert_eq!(
            warn("https://githuh.com", &["github.com"]),
            Some(Resemblance::Typo)
        );
        assert_eq!(
            warn("https://xn--gthub-n2e.com", &["github.com"]),
            Some(Resemblance::Homoglyph)
        );
        assert_eq!(
            warn("https://paypa1.com", &["paypal.com"]),
            Some(Resemblance::Homoglyph)
        );
        assert_eq!(
            warn("https://github.com.login-check.io", &["github.com"]),
            Some(Resemblance::Embedded)
        );
        assert_eq!(
            warn("https://kakao-secure.net", &["kakao.com"]),
            Some(Resemblance::Embedded)
        );
        assert_eq!(
            warn("https://github.co.kr", &["github.com"]),
            Some(Resemblance::OtherSuffix)
        );
    }

    #[test]
    fn leaves_real_and_unrelated_domains_alone() {
        assert_eq!(warn("https://gist.github.com", &["github.com"]), None);
        assert_eq!(warn("https://gitlab.com", &["github.com"]), None);
        assert_eq!(warn("https://naver.com", &["github.com", "naver.com"]), None);
    }
}
