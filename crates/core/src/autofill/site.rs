use crate::import::draft::host;
use crate::items::structured::websites;
use crate::model::{Item, State};

// 페이지 호스트가 항목 웹사이트와 같거나 그 하위 도메인이면 같은 사이트로 본다(login.github.com → github.com).
pub fn same_site(item_host: &str, page_host: &str) -> bool {
    !item_host.is_empty()
        && (item_host == page_host
            || page_host
                .strip_suffix(item_host)
                .is_some_and(|rest| rest.ends_with('.')))
}

pub fn logins<'a>(state: &'a State, url: &str) -> impl Iterator<Item = &'a Item> + 'a {
    let page = host(url);
    state.items().filter(move |item| {
        item.trashed_ms.is_none()
            && !item.draft
            && item.item_type == "login"
            && websites(item).into_iter().any(|w| same_site(&host(w), &page))
    })
}
