use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::Deserialize;

#[derive(Deserialize)]
struct Quirk {
    #[serde(rename = "password-rules")]
    rules: String,
}

static SITES: LazyLock<BTreeMap<String, Quirk>> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../../catalog/password-rules/password-rules.json"
    ))
    .unwrap_or_default()
});

// Apple 목록은 도메인 단위다. accounts.example.com이 없으면 example.com을 본다.
#[must_use]
pub fn rules_for(host: &str) -> Option<&'static str> {
    let host = host.trim().trim_end_matches('.').to_lowercase();
    let mut rest = host.as_str();
    loop {
        if let Some(quirk) = SITES.get(rest) {
            return Some(quirk.rules.as_str());
        }
        let (_, parent) = rest.split_once('.')?;
        if !parent.contains('.') {
            return None;
        }
        rest = parent;
    }
}

#[cfg(test)]
mod tests {
    use super::{SITES, rules_for};
    use crate::password::parse;

    #[test]
    fn every_bundled_rule_parses() {
        assert!(SITES.len() > 400);
        for (site, quirk) in SITES.iter() {
            assert!(parse(&quirk.rules, 20).is_ok(), "{site}: {}", quirk.rules);
        }
    }

    #[test]
    fn falls_back_to_parent_domain() {
        assert!(rules_for("163.com").is_some());
        assert_eq!(rules_for("mail.163.com"), rules_for("163.com"));
        assert_eq!(rules_for("example.invalid"), None);
    }
}
