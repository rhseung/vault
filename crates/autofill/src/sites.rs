use std::sync::LazyLock;

use serde::Deserialize;
use vault_core::registry;

use crate::classify::{FieldHints, Source};
use crate::heuristics::Plan;

include!(concat!(env!("OUT_DIR"), "/sites.rs"));

// 사이트 하나 = 파일 하나(catalog/sites/<도메인>.toml). 휴리스틱으로 못 잡는 사이트를 칸 단위로 못 박는다.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteFile {
    pub hosts: Vec<Pattern>,
    // 비우면 사이트 전체. 가입과 로그인 폼이 같은 칸 이름을 다르게 쓰는 사이트를 가른다.
    #[serde(default)]
    pub paths: Vec<Pattern>,
    #[serde(default)]
    pub fields: Vec<FieldQuirk>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldQuirk {
    pub id: Option<Pattern>,
    pub name: Option<Pattern>,
    pub label: Option<Pattern>,
    pub placeholder: Option<Pattern>,
    pub aria_label: Option<Pattern>,
    pub autocomplete: Option<Pattern>,
    #[serde(rename = "type")]
    pub input_type: Option<Pattern>,
    // class 속성의 낱말 하나라도 맞으면 맞는다.
    pub class: Option<Pattern>,
    // 폼 안에서 몇 번째 칸인지(0부터). 속성이 전부 무작위인 사이트용이다.
    pub index: Option<usize>,
    pub maxlength: Option<u32>,
    pub kind: Option<String>,
    #[serde(default)]
    pub never: bool,
    #[serde(default)]
    pub keypad: bool,
}

// "값"은 대소문자 무시 일치, "값*"은 앞부분 일치, "re:식"은 정규식(대소문자 무시, 앵커는 직접 쓴다).
#[derive(Debug, Clone, Deserialize)]
#[serde(try_from = "String")]
pub enum Pattern {
    Exact(String),
    Prefix(String),
    Regex(regex_lite::Regex),
}

impl TryFrom<String> for Pattern {
    type Error = regex_lite::Error;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        if let Some(re) = raw.strip_prefix("re:") {
            return regex_lite::Regex::new(&format!("(?i){re}")).map(Self::Regex);
        }
        if let Some(prefix) = raw.strip_suffix('*') {
            return Ok(Self::Prefix(prefix.trim().to_lowercase()));
        }
        Ok(Self::Exact(raw.trim().to_lowercase()))
    }
}

impl Pattern {
    #[must_use]
    pub fn matches(&self, text: &str) -> bool {
        let text = text.trim();
        match self {
            Self::Exact(want) => text.to_lowercase() == *want,
            Self::Prefix(want) => text.to_lowercase().starts_with(want.as_str()),
            Self::Regex(re) => re.is_match(text),
        }
    }

    fn covers_host(&self, host: &str) -> bool {
        match self {
            Self::Exact(want) => host == want || host.ends_with(&format!(".{want}")),
            _ => self.matches(host),
        }
    }
}

impl SiteFile {
    /// # Errors
    /// The text is not a valid site file.
    pub fn parse(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    #[must_use]
    pub fn covers(&self, host: &str, path: &str) -> bool {
        let host = host.trim().trim_end_matches('.').to_lowercase();
        self.hosts.iter().any(|h| h.covers_host(&host))
            && (self.paths.is_empty() || self.paths.iter().any(|p| p.matches(path)))
    }
}

impl FieldQuirk {
    #[must_use]
    pub fn matches(&self, index: usize, hints: &FieldHints<'_>) -> bool {
        let checks: [(&Option<Pattern>, Option<&str>); 7] = [
            (&self.id, hints.id),
            (&self.name, hints.name),
            (&self.label, hints.label),
            (&self.placeholder, hints.placeholder),
            (&self.aria_label, hints.aria_label),
            (&self.autocomplete, hints.autocomplete),
            (&self.input_type, hints.input_type),
        ];
        let class = self.class.as_ref().is_none_or(|p| {
            hints
                .class_name
                .is_some_and(|c| c.split_whitespace().any(|t| p.matches(t)))
        });
        let any = checks.iter().any(|(p, _)| p.is_some())
            || self.class.is_some()
            || self.index.is_some()
            || self.maxlength.is_some();
        any && class
            && checks
                .iter()
                .all(|(p, have)| p.as_ref().is_none_or(|p| have.is_some_and(|h| p.matches(h))))
            && self.index.is_none_or(|i| i == index)
            && self.maxlength.is_none_or(|n| hints.max_length == Some(n))
    }

    fn kind(&self) -> Option<&'static str> {
        let kind = self.kind.as_deref()?;
        registry::fill_kinds().iter().find(|k| k.id == kind).map(|k| k.id)
    }
}

static SITES: LazyLock<Vec<SiteFile>> = LazyLock::new(|| {
    BUNDLED
        .iter()
        .filter_map(|(_, text)| SiteFile::parse(text).ok())
        .collect()
});

pub(crate) fn apply<'s>(
    files: impl IntoIterator<Item = &'s SiteFile>,
    host: &str,
    path: &str,
    plan: &mut Plan<'_, '_>,
    keypad: &mut [bool],
) {
    for file in files.into_iter().filter(|f| f.covers(host, path)) {
        for quirk in &file.fields {
            for (i, hints) in plan.fields().iter().enumerate() {
                if !quirk.matches(i, hints) {
                    continue;
                }
                if quirk.keypad {
                    keypad[i] = true;
                }
                if quirk.never {
                    plan.lock(i, Source::Site, None);
                } else if let Some(kind) = quirk.kind() {
                    plan.lock(i, Source::Site, Some(kind));
                }
            }
        }
    }
}

pub(crate) fn bundled() -> &'static [SiteFile] {
    &SITES
}

#[cfg(test)]
mod tests {
    use super::{BUNDLED, SiteFile};
    use crate::classify::FieldHints;

    #[test]
    fn every_bundled_site_file_is_valid() {
        for (name, text) in BUNDLED {
            let file = SiteFile::parse(text);
            assert!(file.is_ok(), "{name}: {file:?}");
            for quirk in file.iter().flat_map(|f| &f.fields) {
                assert!(
                    quirk.never || quirk.keypad || quirk.kind().is_some(),
                    "{name}: a field needs kind, never or keypad"
                );
            }
        }
    }

    #[test]
    fn hosts_cover_subdomains() {
        let file = SiteFile::parse("hosts = [\"example.co.kr\"]").ok();
        assert!(file.as_ref().is_some_and(|f| f.covers("www.Example.co.kr.", "/")));
        assert!(!file.is_some_and(|f| f.covers("badexample.co.kr", "/")));
    }

    #[test]
    fn patterns_match_exactly_by_prefix_or_by_regex() {
        let file = SiteFile::parse(
            r#"
hosts = ["re:^(www|m)\\.shop\\.example$"]
paths = ["/member/join*"]

[[fields]]
name = "re:^hp_?[23]$"
kind = "tel"

[[fields]]
id = "card*"
maxlength = 4
kind = "cc-number"

[[fields]]
index = 0
type = "text"
kind = "username"
"#,
        );
        assert!(file.is_ok(), "{file:?}");
        let Ok(file) = file else { return };
        assert!(file.covers("m.shop.example", "/member/join/step2"));
        assert!(!file.covers("m.shop.example", "/member/login"));
        assert!(!file.covers("api.shop.example", "/member/join"));
        let hints = |name, id, max_length| FieldHints {
            name: Some(name),
            id: Some(id),
            input_type: Some("text"),
            max_length,
            ..FieldHints::default()
        };
        assert!(file.fields[0].matches(3, &hints("HP_2", "x", None)));
        assert!(!file.fields[0].matches(3, &hints("hp1", "x", None)));
        assert!(file.fields[1].matches(5, &hints("n", "cardNo3", Some(4))));
        assert!(!file.fields[1].matches(5, &hints("n", "cardNo3", Some(16))));
        assert!(file.fields[2].matches(0, &hints("a", "b", None)));
        assert!(!file.fields[2].matches(1, &hints("a", "b", None)));
    }

    #[test]
    fn a_broken_regex_rejects_the_file() {
        assert!(SiteFile::parse("hosts = [\"re:(\"]").is_err());
    }
}
