use crate::items::layout;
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

// 페이지에 맞는 웹사이트 필드 가운데 자동 제출을 정해 둔 첫 필드를 따른다.
pub fn autosubmit(item: &Item, url: &str) -> Option<bool> {
    let spec = layout::spec(item).ok()?;
    layout::ordered(item, spec)
        .into_iter()
        .filter(|f| f.kind == FieldKind::Url)
        .filter(|f| {
            let mode = f
                .field
                .url_match
                .as_deref()
                .and_then(|m| m.parse().ok())
                .unwrap_or_default();
            urls::strength(f.field.value.expose().trim(), mode, url).is_some()
        })
        .find_map(|f| f.field.autosubmit)
}

pub fn on_page(item: &Item, url: &str) -> Option<Strength> {
    website_matches(item)
        .into_iter()
        .filter_map(|(saved, mode)| urls::strength(saved, mode, url))
        .max()
}

pub fn logins<'a>(state: &'a State, url: &str) -> impl Iterator<Item = &'a Item> + 'a {
    let url = url.to_owned();
    state.items().filter(move |item| {
        item.trashed_ms.is_none() && !item.draft && item.item_type == "login" && on_page(item, &url).is_some()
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
