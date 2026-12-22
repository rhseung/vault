use serde::Serialize;

use crate::model::Item;
use crate::registry::FieldKind;

use super::layout;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum IconSource {
    TouchIcon,
    Manifest,
    Icon,
    Favicon,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IconCandidate {
    pub url: String,
    // 0은 크기를 밝히지 않은 아이콘이다.
    pub size: u32,
    pub source: IconSource,
}

// 목록 아이콘에 쓸 사이트. 첫 웹사이트 필드의 호스트이고, 앞의 www.는 뺀다.
pub fn site(item: &Item) -> Option<String> {
    let spec = layout::spec(item).ok()?;
    layout::ordered(item, spec)
        .into_iter()
        .filter(|f| f.kind == FieldKind::Url)
        .map(|f| host(f.field.value.expose()))
        .find(|h| is_host(h))
}

// 목록 아이콘에 쓸 사이트. 사용자가 고른 사이트가 있으면 그것, 없으면 첫 웹사이트.
pub fn shown_site(item: &Item) -> Option<String> {
    match item.icon.as_deref().and_then(choice) {
        Some(Choice::Site(host)) => Some(host.to_owned()),
        _ => site(item),
    }
}

// 화면이 직접 그리는 아이콘(이모지, 앱, 이미지). 사이트를 고른 경우는 shown_site로 나간다.
pub fn shown_icon(item: &Item) -> Option<String> {
    item.icon
        .clone()
        .filter(|icon| !matches!(choice(icon), Some(Choice::Site(_)) | None))
}

pub fn sites(item: &Item) -> Vec<String> {
    let Ok(spec) = layout::spec(item) else {
        return Vec::new();
    };
    let mut hosts: Vec<String> = Vec::new();
    for field in layout::ordered(item, spec) {
        let host = host(field.field.value.expose());
        if field.kind == FieldKind::Url && is_host(&host) && !hosts.contains(&host) {
            hosts.push(host);
        }
    }
    hosts
}

// 항목 레코드에 그대로 실려 기기마다 동기화되므로 작은 그림만 받는다.
pub const IMAGE_LIMIT: usize = 24 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice<'a> {
    Emoji(&'a str),
    App(&'a str),
    Site(&'a str),
    Image(&'a str),
}

pub fn choice(icon: &str) -> Option<Choice<'_>> {
    let (kind, rest) = icon.split_once(':')?;
    let picked = match kind {
        "emoji" => Choice::Emoji(rest),
        "app" => Choice::App(rest),
        "site" => Choice::Site(rest),
        "image" => Choice::Image(rest),
        _ => return None,
    };
    valid(picked).then_some(picked)
}

fn valid(choice: Choice<'_>) -> bool {
    match choice {
        Choice::Emoji(text) => {
            !text.is_empty()
                && text.len() <= 32
                && !text
                    .chars()
                    .any(|c| c.is_whitespace() || c.is_control() || c.is_ascii_alphanumeric())
        }
        Choice::App(bundle) => {
            bundle.contains('.')
                && bundle.len() <= 255
                && bundle
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        }
        Choice::Site(host) => is_host(host),
        Choice::Image(encoded) => {
            use base64::Engine as _;
            base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .is_ok_and(|bytes| {
                    bytes.len() <= IMAGE_LIMIT
                        && (bytes.starts_with(b"\x89PNG\r\n\x1a\n") || bytes.starts_with(&[0xFF, 0xD8, 0xFF]))
                })
        }
    }
}

pub fn host(url: &str) -> String {
    let url = url.trim();
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = host
        .split(':')
        .next()
        .unwrap_or_default()
        .trim_end_matches('.')
        .to_lowercase();
    host.strip_prefix("www.").map_or(host.clone(), str::to_owned)
}

// 사이트 아이콘은 공개 인터넷 도메인에서만 받는다. 사설 주소와 IP로 요청을 보내지 않는다.
fn is_host(host: &str) -> bool {
    let labels: Vec<&str> = host.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty() && l.len() <= 63 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
        && !labels.iter().all(|l| l.chars().all(|c| c.is_ascii_digit()))
        && !matches!(
            labels.last(),
            Some(&("local" | "internal" | "lan" | "home" | "localhost" | "test"))
        )
}

// 사이트 첫 페이지 HTML에서 아이콘 후보를 좋은 것부터 고른다. 아이콘 링크가 없어도 /favicon.ico는 마지막에 둔다.
pub fn candidates(html: &str, page: &str) -> Vec<IconCandidate> {
    let mut found: Vec<IconCandidate> = Vec::new();
    for tag in link_tags(html) {
        let rel = attr(tag, "rel").unwrap_or_default().to_ascii_lowercase();
        let Some(href) = attr(tag, "href") else { continue };
        let rels: Vec<&str> = rel.split_ascii_whitespace().collect();
        let source = if rels.iter().any(|r| r.starts_with("apple-touch-icon")) {
            IconSource::TouchIcon
        } else if rels.contains(&"icon") {
            IconSource::Icon
        } else {
            continue;
        };
        if is_svg(href, attr(tag, "type")) {
            continue;
        }
        let Some(url) = resolve(page, href) else { continue };
        let size = attr(tag, "sizes").map_or(0, largest_size);
        found.push(IconCandidate { url, size, source });
    }
    if let Some(origin) = origin(page) {
        found.push(IconCandidate {
            url: format!("{origin}/favicon.ico"),
            size: 0,
            source: IconSource::Favicon,
        });
    }
    rank(found)
}

pub fn manifest_url(html: &str, page: &str) -> Option<String> {
    link_tags(html)
        .find(|tag| {
            attr(tag, "rel").is_some_and(|rel| {
                rel.split_ascii_whitespace()
                    .any(|r| r.eq_ignore_ascii_case("manifest"))
            })
        })
        .and_then(|tag| attr(tag, "href"))
        .and_then(|href| resolve(page, href))
}

pub fn manifest_candidates(json: &str, manifest: &str) -> Vec<IconCandidate> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let icons = value["icons"].as_array().cloned().unwrap_or_default();
    let found = icons
        .iter()
        .filter(|icon| {
            icon["purpose"]
                .as_str()
                .is_none_or(|p| p.split_ascii_whitespace().any(|p| p == "any"))
        })
        .filter_map(|icon| {
            let src = icon["src"].as_str()?;
            if is_svg(src, icon["type"].as_str()) {
                return None;
            }
            Some(IconCandidate {
                url: resolve(manifest, src)?,
                size: icon["sizes"].as_str().map_or(0, largest_size),
                source: IconSource::Manifest,
            })
        })
        .collect();
    rank(found)
}

// 목록 아이콘은 26pt(2배 52px)라 64px 안팎이 가장 알맞다. 그보다 크면 작은 것부터, 크기를 모르면 그 뒤에 둔다.
fn rank(mut found: Vec<IconCandidate>) -> Vec<IconCandidate> {
    const GOOD: u32 = 64;
    found.sort_by_key(|c| {
        let fit = match c.size {
            0 => (1, 0),
            s if s >= GOOD => (0, s),
            s => (2, u32::MAX - s),
        };
        let source = match c.source {
            IconSource::Favicon => 1,
            _ => 0,
        };
        (source, fit, c.source)
    });
    let mut seen = std::collections::BTreeSet::new();
    found.retain(|c| seen.insert(c.url.clone()));
    found
}

fn is_svg(href: &str, mime: Option<&str>) -> bool {
    mime.is_some_and(|m| m.contains("svg"))
        || href
            .split(['?', '#'])
            .next()
            .is_some_and(|p| p.to_ascii_lowercase().ends_with(".svg"))
}

fn largest_size(sizes: &str) -> u32 {
    sizes
        .split_ascii_whitespace()
        .filter_map(|s| {
            let (w, h) = s
                .to_ascii_lowercase()
                .split_once('x')
                .map(|(w, h)| (w.to_owned(), h.to_owned()))?;
            Some(w.parse::<u32>().ok()?.min(h.parse::<u32>().ok()?))
        })
        .max()
        .unwrap_or(0)
}

fn link_tags(html: &str) -> impl Iterator<Item = &str> {
    let lower = html.to_ascii_lowercase();
    let head_end = lower.find("</head").unwrap_or(lower.len());
    let mut spans = Vec::new();
    let mut from = 0;
    while let Some(i) = lower[from..head_end].find("<link") {
        let start = from + i + "<link".len();
        let end = lower[start..].find('>').map_or(lower.len(), |e| start + e);
        spans.push((start, end));
        from = end.min(head_end);
    }
    spans.into_iter().map(move |(s, e)| &html[s..e])
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let lower = tag.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut from = 0;
    while let Some(i) = lower[from..].find(name) {
        let at = from + i;
        from = at + name.len();
        let before_ok = at == 0 || bytes[at - 1].is_ascii_whitespace();
        let rest = lower[from..].trim_start();
        if !before_ok || !rest.starts_with('=') {
            continue;
        }
        let value_at = lower.len() - rest.len() + 1;
        let value = tag[value_at..].trim_start();
        let offset = tag.len() - value.len();
        let raw = match value.chars().next() {
            Some(q @ ('"' | '\'')) => {
                let inner = &tag[offset + 1..];
                inner.split(q).next().unwrap_or_default()
            }
            _ => value
                .split(|c: char| c.is_ascii_whitespace() || c == '/')
                .next()
                .unwrap_or_default(),
        }
        .trim();
        return (!raw.is_empty()).then_some(raw);
    }
    None
}

fn origin(page: &str) -> Option<String> {
    let rest = page.strip_prefix("https://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    (!authority.is_empty()).then(|| format!("https://{authority}"))
}

// 아이콘은 https로만 받는다. http 주소는 https로 올려 시도한다.
fn resolve(base: &str, href: &str) -> Option<String> {
    let href = href.trim().replace("&amp;", "&");
    if href.starts_with("data:") {
        return None;
    }
    if let Some(rest) = href.strip_prefix("https://") {
        return Some(format!("https://{rest}"));
    }
    if let Some(rest) = href.strip_prefix("http://") {
        return Some(format!("https://{rest}"));
    }
    if let Some(rest) = href.strip_prefix("//") {
        return Some(format!("https://{rest}"));
    }
    let origin = origin(base)?;
    if href.starts_with('/') {
        return Some(format!("{origin}{href}"));
    }
    if href.contains("://") {
        return None;
    }
    let path = base
        .strip_prefix(&origin)
        .unwrap_or_default()
        .split(['?', '#'])
        .next()
        .unwrap_or_default();
    let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
    Some(format!("{origin}{dir}/{href}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://github.com/login";

    #[test]
    fn prefers_a_sized_touch_icon_and_keeps_favicon_last() {
        let html = r#"<html><head>
            <link rel="icon" href="/favicon-16.png" sizes="16x16">
            <LINK REL='apple-touch-icon' SIZES='180x180' HREF='/apple-touch-icon.png'>
            <link rel="icon" type="image/svg+xml" href="/logo.svg">
            <link rel="shortcut icon" href="https://cdn.example.com/icon-96.png" sizes="96x96">
            <link rel="manifest" href="manifest.json">
        </head><body><link rel="icon" href="/late.png"></body></html>"#;
        let urls: Vec<String> = candidates(html, PAGE).into_iter().map(|c| c.url).collect();
        assert_eq!(
            urls,
            [
                "https://cdn.example.com/icon-96.png",
                "https://github.com/apple-touch-icon.png",
                "https://github.com/favicon-16.png",
                "https://github.com/favicon.ico",
            ]
        );
        assert_eq!(
            manifest_url(html, PAGE).as_deref(),
            Some("https://github.com/manifest.json")
        );
    }

    #[test]
    fn without_links_only_the_root_favicon_is_tried() {
        let found = candidates(
            "<html><head><title>x</title></head></html>",
            "https://example.com/",
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].source, IconSource::Favicon);
        assert_eq!(found[0].url, "https://example.com/favicon.ico");
    }

    #[test]
    fn relative_and_insecure_links_resolve_to_https() {
        assert_eq!(
            resolve("https://a.com/x/y?q=1", "icon.png").as_deref(),
            Some("https://a.com/x/icon.png")
        );
        assert_eq!(
            resolve(PAGE, "//cdn.a.com/i.png").as_deref(),
            Some("https://cdn.a.com/i.png")
        );
        assert_eq!(
            resolve(PAGE, "http://a.com/i.png").as_deref(),
            Some("https://a.com/i.png")
        );
        assert_eq!(resolve(PAGE, "data:image/png;base64,AAAA"), None);
        assert_eq!(resolve(PAGE, "javascript://x"), None);
    }

    #[test]
    fn manifest_icons_skip_maskable_and_svg() {
        let json = r#"{"icons":[
            {"src":"/m-512.png","sizes":"512x512","purpose":"maskable"},
            {"src":"/a-192.png","sizes":"192x192"},
            {"src":"/a.svg","sizes":"any"},
            {"src":"icons/a-48.png","sizes":"48x48","purpose":"any maskable"}
        ]}"#;
        let urls: Vec<String> = manifest_candidates(json, "https://app.com/static/manifest.json")
            .into_iter()
            .map(|c| c.url)
            .collect();
        assert_eq!(
            urls,
            [
                "https://app.com/a-192.png",
                "https://app.com/static/icons/a-48.png"
            ]
        );
        assert_eq!(manifest_candidates("not json", "https://app.com/m.json"), []);
    }

    #[test]
    fn sites_are_public_hosts_only() {
        assert_eq!(host("https://www.GitHub.com:443/login"), "github.com");
        assert_eq!(host("accounts.google.com/signin"), "accounts.google.com");
        assert!(is_host("github.com"));
        assert!(!is_host("localhost"));
        assert!(!is_host("192.168.0.1"));
        assert!(!is_host("router.local"));
        assert!(!is_host("bad host.com"));
    }
}
