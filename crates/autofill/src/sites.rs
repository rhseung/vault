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
    pub hosts: Vec<String>,
    #[serde(default)]
    pub fields: Vec<FieldQuirk>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldQuirk {
    pub id: Option<String>,
    pub name: Option<String>,
    pub label: Option<String>,
    // class 속성의 낱말 하나와 같으면 맞는다.
    pub class: Option<String>,
    pub kind: Option<String>,
    #[serde(default)]
    pub never: bool,
    #[serde(default)]
    pub keypad: bool,
}

impl SiteFile {
    /// # Errors
    /// The text is not a valid site file.
    pub fn parse(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    #[must_use]
    pub fn covers(&self, host: &str) -> bool {
        let host = host.trim().trim_end_matches('.').to_lowercase();
        self.hosts.iter().any(|h| {
            let h = h.to_lowercase();
            host == h || host.ends_with(&format!(".{h}"))
        })
    }
}

impl FieldQuirk {
    #[must_use]
    pub fn matches(&self, hints: &FieldHints<'_>) -> bool {
        let same = |want: &Option<String>, have: Option<&str>| {
            want.as_ref()
                .is_none_or(|w| have.is_some_and(|h| h.trim().eq_ignore_ascii_case(w)))
        };
        let class = self.class.as_ref().is_none_or(|w| {
            hints
                .class_name
                .is_some_and(|c| c.split_whitespace().any(|t| t.eq_ignore_ascii_case(w)))
        });
        let any = self.id.is_some() || self.name.is_some() || self.label.is_some() || self.class.is_some();
        any && same(&self.id, hints.id)
            && same(&self.name, hints.name)
            && same(&self.label, hints.label)
            && class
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
    plan: &mut Plan<'_, '_>,
    keypad: &mut [bool],
) {
    for file in files.into_iter().filter(|f| f.covers(host)) {
        for quirk in &file.fields {
            for (i, hints) in plan.fields().iter().enumerate() {
                if !quirk.matches(hints) {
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
        assert!(file.as_ref().is_some_and(|f| f.covers("www.Example.co.kr.")));
        assert!(!file.is_some_and(|f| f.covers("badexample.co.kr")));
    }
}
