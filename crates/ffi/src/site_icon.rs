use vault_core::items::site_icon::{self, IconCandidate};

#[derive(Debug, Clone, uniffi::Record)]
pub struct SiteIconCandidate {
    pub url: String,
    pub size: u32,
    pub touch_icon: bool,
}

impl From<IconCandidate> for SiteIconCandidate {
    fn from(candidate: IconCandidate) -> Self {
        Self {
            url: candidate.url,
            size: candidate.size,
            touch_icon: candidate.source == site_icon::IconSource::TouchIcon,
        }
    }
}

#[uniffi::export]
#[must_use]
pub fn site_icon_candidates(html: &str, page_url: &str) -> Vec<SiteIconCandidate> {
    site_icon::candidates(html, page_url)
        .into_iter()
        .map(Into::into)
        .collect()
}

#[uniffi::export]
#[must_use]
pub fn site_icon_manifest_url(html: &str, page_url: &str) -> Option<String> {
    site_icon::manifest_url(html, page_url)
}

#[uniffi::export]
#[must_use]
pub fn site_icon_manifest_candidates(json: &str, manifest_url: &str) -> Vec<SiteIconCandidate> {
    site_icon::manifest_candidates(json, manifest_url)
        .into_iter()
        .map(Into::into)
        .collect()
}
