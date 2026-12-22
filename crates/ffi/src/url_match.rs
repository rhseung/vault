use std::str::FromStr;

use vault_core::urls::{self, UrlMatch};

// 시스템 자동완성 목록도 확장과 같은 판정(공유 도메인, 일치 방식)을 쓰도록 코어에 묻는다.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn url_matches(saved: String, mode: String, page: String) -> bool {
    let mode = UrlMatch::from_str(&mode).unwrap_or_default();
    urls::matches(&saved, mode, &page)
}

#[cfg(test)]
mod tests {
    use super::url_matches;

    #[test]
    fn follows_core_matching() {
        assert!(url_matches(
            "https://login.example.com".into(),
            "domain".into(),
            "https://www.example.com".into()
        ));
        assert!(url_matches(
            "themeforest.net".into(),
            "domain".into(),
            "https://envato.com".into()
        ));
        assert!(!url_matches(
            "https://gist.github.com".into(),
            "host".into(),
            "https://github.com".into()
        ));
    }
}
