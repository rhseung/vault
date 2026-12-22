use std::collections::BTreeMap;
use std::sync::OnceLock;

use regex_lite::Regex;
use serde::Deserialize;

include!(concat!(env!("OUT_DIR"), "/secret_rules.rs"));

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    title: String,
    pattern: String,
    keywords: Vec<String>,
    entropy: Option<f64>,
    #[serde(default)]
    mixed: bool,
    #[serde(default)]
    generic: bool,
}

pub struct Rule {
    pub id: &'static str,
    pub title: String,
    pattern: Regex,
    keywords: Vec<String>,
    entropy: Option<f64>,
    mixed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub rule: &'static str,
    pub line: usize,
    pub column: usize,
    pub length: usize,
}

// 규칙 파일이 틀리면 그 규칙만 빠진다. 테스트(every_rule_loads)가 잡는다.
pub fn rules() -> &'static [Rule] {
    static RULES: OnceLock<Vec<Rule>> = OnceLock::new();
    RULES.get_or_init(|| {
        let mut rules: Vec<(bool, Rule)> = BUNDLED
            .iter()
            .filter_map(|(id, text)| {
                let file: File = toml::from_str(text).ok()?;
                Some((
                    file.generic,
                    Rule {
                        id,
                        title: file.title,
                        pattern: Regex::new(&file.pattern).ok()?,
                        keywords: file.keywords.iter().map(|k| k.to_lowercase()).collect(),
                        entropy: file.entropy,
                        mixed: file.mixed,
                    },
                ))
            })
            .collect();
        rules.sort_by_key(|(generic, _)| *generic);
        rules.into_iter().map(|(_, rule)| rule).collect()
    })
}

pub fn title(id: &str) -> &str {
    rules()
        .iter()
        .find(|r| r.id == id)
        .map_or(id, |r| r.title.as_str())
}

const ALLOW: &[&str] = &["vault-scan: allow", "vault-scan:allow"];

// 문서와 예제에 흔한 자리표시 값. 진짜 키는 이런 낱말을 담지 않는다.
const PLACEHOLDERS: &[&str] = &[
    "example",
    "placeholder",
    "changeme",
    "your_",
    "your-",
    "xxxx",
    "****",
    "dummy",
    "sample",
    "redacted",
    "<",
    "${",
    "{{",
    "%(",
    "process.env",
    "os.environ",
    "getenv",
];

const WORDS: &[&str] = &[
    "password", "pass", "secret", "root", "admin", "postgres", "mysql", "test", "hunter2",
];

fn placeholder(value: &str) -> bool {
    let lower = value.to_lowercase();
    lower.starts_with("vault://")
        || WORDS.contains(&lower.as_str())
        || PLACEHOLDERS.iter().any(|p| lower.contains(p))
        || value.chars().all(|c| c == value.chars().next().unwrap_or(' '))
}

// 식별자처럼 생긴 값(password_reset_token)은 글자와 숫자가 섞이지 않는다.
fn mixed(value: &str) -> bool {
    value.chars().any(|c| c.is_ascii_digit()) && value.chars().any(|c| c.is_ascii_alphabetic())
}

fn count(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

pub fn entropy(value: &str) -> f64 {
    let mut counts: BTreeMap<char, usize> = BTreeMap::new();
    for c in value.chars() {
        *counts.entry(c).or_default() += 1;
    }
    let total = count(value.chars().count());
    counts
        .values()
        .map(|&n| {
            let p = count(n) / total;
            -p * p.log2()
        })
        .sum()
}

// 같은 자리를 여러 규칙이 잡으면 먼저 잡은 규칙 하나만 남긴다. 모양이 정해진 규칙이 generic 규칙보다 먼저 돈다.
pub fn scan(text: &str) -> Vec<Hit> {
    let mut hits = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if line.len() > 4096 || ALLOW.iter().any(|a| line.contains(a)) {
            continue;
        }
        let lower = line.to_lowercase();
        let mut taken: Vec<(usize, usize)> = Vec::new();
        for rule in rules() {
            if !rule.keywords.iter().any(|k| lower.contains(k.as_str())) {
                continue;
            }
            for caps in rule.pattern.captures_iter(line) {
                let Some(found) = caps.get(1).or_else(|| caps.get(0)) else {
                    continue;
                };
                let value = found.as_str();
                if placeholder(value)
                    || rule.entropy.is_some_and(|min| entropy(value) < min)
                    || (rule.mixed && !mixed(value))
                {
                    continue;
                }
                if taken.iter().any(|&(s, e)| found.start() < e && s < found.end()) {
                    continue;
                }
                taken.push((found.start(), found.end()));
                hits.push(Hit {
                    rule: rule.id,
                    line: index + 1,
                    column: line[..found.start()].chars().count() + 1,
                    length: value.chars().count(),
                });
            }
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::{BUNDLED, rules, scan};

    #[test]
    fn every_rule_loads() {
        assert_eq!(rules().len(), BUNDLED.len());
    }

    fn found(text: &str) -> Vec<&'static str> {
        scan(text).into_iter().map(|h| h.rule).collect()
    }

    // 테스트 값은 규칙 모양만 맞춘 가짜다.
    #[test]
    fn finds_known_token_shapes() {
        let github = format!("token = \"ghp_{}\"", "aB3dE6gH9jK2mN5pQ8sT1vW4yZ7bC0eF3hJ6");
        assert_eq!(found(&github), ["github-token"]);
        let aws = format!("AWS_ACCESS_KEY_ID={}", "AKIAZ7Q4M2X9P3L8K5N6");
        assert_eq!(found(&aws), ["aws-access-key"]);
        assert_eq!(found("-----BEGIN OPENSSH PRIVATE KEY-----"), ["private-key"]);
        assert_eq!(
            found(r#"{"key":"-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASC"}"#),
            ["private-key"]
        );
        assert_eq!(
            found(r#"const HEADER: &str = "-----BEGIN PRIVATE KEY-----";"#),
            Vec::<&str>::new()
        );
        let db = "DATABASE_URL=postgres://app:Zq8vR2mXw7Lp@db.internal:5432/app";
        assert_eq!(found(db), ["database-url"]);
        let anthropic = format!(
            "sk-ant-api03-{}",
            "Xy9Kq2Lm7Np4Rs8Tv3Wz6Ab1Cd5Ef0Gh4Ij8Kl2Mn6Op0Qr4St8Uv2Wx6Yz0"
        );
        assert_eq!(found(&anthropic), ["anthropic-key"]);
    }

    #[test]
    fn generic_assignments_need_random_looking_values() {
        assert_eq!(found("STRIPE_SECRET=Hq7Lr2Wx9Zp4Kd8Mf3Tv6Bn1"), ["assignment"]);
        assert_eq!(found("API_KEY=aaaaaaaaaaaaaaaaaaaa"), Vec::<&str>::new());
        assert_eq!(
            found("password = \"password_reset_token_name\""),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn skips_references_placeholders_and_allowed_lines() {
        assert_eq!(
            found("OPENAI_API_KEY=vault://dev/openai/token"),
            Vec::<&str>::new()
        );
        assert_eq!(
            found("DATABASE_URL=postgres://user:${DB_PASSWORD}@localhost/app"),
            Vec::<&str>::new()
        );
        assert_eq!(
            found("API_TOKEN=your-api-token-goes-here-123"),
            Vec::<&str>::new()
        );
        let allowed = format!("AKIA{} # vault-scan: allow", "Z7Q4M2X9P3L8K5N6");
        assert_eq!(found(&allowed), Vec::<&str>::new());
    }

    #[test]
    fn reports_the_position_not_the_value() {
        let hits = scan(&format!("\n  key: AKIA{}", "Z7Q4M2X9P3L8K5N6"));
        assert_eq!((hits[0].line, hits[0].column, hits[0].length), (2, 8, 20));
    }
}
