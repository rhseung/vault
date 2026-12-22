use crate::items::layout;
use crate::items::structured::text;
use crate::model::{Item, State};
use crate::registry::FieldKind;
use crate::urls::{self, Strength, UrlMatch};

pub fn website_matches(item: &Item) -> Vec<(&str, UrlMatch)> {
    let Ok(spec) = layout::spec(item) else {
        return Vec::new();
    };
    layout::ordered(item, spec)
        .into_iter()
        .filter(|f| f.kind == FieldKind::Url)
        .map(|f| {
            let mode = f
                .field
                .url_match
                .as_deref()
                .and_then(|m| m.parse().ok())
                .unwrap_or_default();
            (f.field.value.expose().trim(), mode)
        })
        .filter(|(v, _)| !v.is_empty())
        .collect()
}

// 페이지에 가장 잘 맞는 웹사이트 필드부터 보고, 자동 제출을 정해 둔 첫 필드를 따른다.
pub fn autosubmit(item: &Item, url: &str) -> Option<bool> {
    let spec = layout::spec(item).ok()?;
    let mut matched: Vec<_> = layout::ordered(item, spec)
        .into_iter()
        .filter(|f| f.kind == FieldKind::Url)
        .filter_map(|f| {
            let mode = f
                .field
                .url_match
                .as_deref()
                .and_then(|m| m.parse().ok())
                .unwrap_or_default();
            urls::strength(f.field.value.expose().trim(), mode, url).map(|s| (s, f.field.autosubmit))
        })
        .collect();
    matched.sort_by_key(|(strength, _)| std::cmp::Reverse(*strength));
    matched.into_iter().find_map(|(_, autosubmit)| autosubmit)
}

pub fn on_page(item: &Item, url: &str) -> Option<Strength> {
    website_matches(item)
        .into_iter()
        .filter_map(|(saved, mode)| urls::strength(saved, mode, url))
        .max()
}

pub fn same_host(item: &Item, url: &str) -> bool {
    website_matches(item)
        .iter()
        .any(|(saved, _)| urls::same_host_ignoring_www(saved, url))
}

pub fn under_host(item: &Item, url: &str) -> bool {
    website_matches(item)
        .iter()
        .any(|(saved, mode)| *mode == UrlMatch::Domain && urls::page_under_saved_host(saved, url))
}

// 저장한 호스트의 하위 도메인 페이지(naver.com 항목, nid.naver.com 로그인)도 같은 사이트로 보되 같은 호스트보다 뒤에 고른다.
// 저장할 때 고칠 로그인 후보, 잘 맞는 것부터. 저장은 로그인 다음 페이지에서 오므로 일치 방식과 상관없이
// 호스트가 같으면 넣는다. 도메인만 같은 항목(portal.univ.ac.kr과 lms.univ.ac.kr)은 비밀번호가 다를 수 있어
// 이 페이지에서 쓴 비밀번호가 같을 때만 넣는다.
pub fn save_candidates<'a>(state: &'a State, url: &str, password: &str) -> Vec<&'a Item> {
    let mut items: Vec<&Item> = state
        .items()
        .filter(|i| i.in_use() && i.item_type == "login")
        .filter(|i| {
            let strength = on_page(i, url);
            strength > Some(Strength::Domain)
                || same_host(i, url)
                || under_host(i, url)
                || (strength.is_some() && text(i, "password") == password)
        })
        .collect();
    // 같은 호스트를 맨 먼저 본다. 주소 전체 항목은 강도가 없어도 상위 도메인 항목보다 앞선다.
    items.sort_by_key(|i| std::cmp::Reverse((same_host(i, url), on_page(i, url), under_host(i, url))));
    items
}

pub fn logins<'a>(state: &'a State, url: &str) -> impl Iterator<Item = &'a Item> + 'a {
    let url = url.to_owned();
    state.items().filter(move |item| {
        item.in_use() && !item.draft && item.item_type == "login" && on_page(item, &url).is_some()
    })
}

#[cfg(test)]
mod tests {
    use super::on_page;
    use crate::model::{Field, Item, ItemId};
    use crate::urls::Strength;

    fn login(url: &str, mode: Option<&str>) -> Item {
        let mut item = Item::new(ItemId("i1".into()), "login", "GitHub", 0);
        let mut field = Field::new(url);
        field.url_match = mode.map(str::to_owned);
        item.fields.insert("website".into(), field);
        item
    }

    #[test]
    fn follows_the_match_mode_of_each_website() {
        let page = "https://gist.github.com/new";
        assert_eq!(on_page(&login("github.com", None), page), Some(Strength::Domain));
        assert_eq!(on_page(&login("github.com", Some("host")), page), None);
        assert_eq!(
            on_page(&login("gist.github.com", Some("host")), page),
            Some(Strength::Host)
        );
        assert_eq!(
            on_page(&login("https://gist.github.com/new", Some("exact")), page),
            Some(Strength::Exact)
        );
        assert_eq!(on_page(&login("github.com", Some("never")), page), None);
    }
}
