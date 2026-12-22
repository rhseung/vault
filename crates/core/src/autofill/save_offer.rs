use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::{rule, site};
use crate::import::draft::host;
use crate::items::structured::text;
use crate::model::{ItemId, Secret, State};
use crate::registry::{Env, OpError};
use crate::saving::{FormKind, SaveOffer, Saved, Submission, decide};
use crate::urls::{self, Strength};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub url: String,
    pub username: String,
    pub password: Secret,
    pub new_password: Option<Secret>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Offer {
    Nothing,
    New,
    Update,
    Finish,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub offer: Offer,
    pub item: Option<ItemId>,
    pub title: String,
}

// 값을 맞춰 보는 쪽은 맥 앱이고 내보내는 것은 물을지 말지뿐이다. 그래도 맞혀 보기 통로가 되므로 에이전트에게는 닫는다.
#[query(
    id = "autofill.save-offer",
    summary = "Decide whether to offer saving what a page was signed in with",
    access = "reveal"
)]
pub fn run(state: &State, input: Input, _env: &Env) -> Result<Output, OpError> {
    let page = host(&input.url);
    // 저장한 호스트는 www.를 남기고, 여기 page는 뗀 것이라 둘 다 떼고 맞춘다.
    let never = rule::never_save(state)
        .iter()
        .any(|h| h.strip_prefix("www.").unwrap_or(h) == page);
    if page.is_empty() || never {
        return Ok(Output {
            offer: Offer::Nothing,
            item: None,
            title: page,
        });
    }
    // 잘 맞는 항목부터 넘겨, 같은 아이디가 여럿이면 가장 가까운 사이트의 항목을 고친다.
    let mut items: Vec<_> = state
        .items()
        .filter(|i| i.in_use() && i.item_type == "login" && site::on_page(i, &input.url).is_some())
        .collect();
    items.sort_by_key(|i| std::cmp::Reverse(site::on_page(i, &input.url)));
    // 도메인만 같은 항목(형제 하위 도메인, 공유 도메인)은 이 페이지에서 쓴 비밀번호가 같을 때만 같은 계정으로 본다.
    // 아니면 save-login처럼 새로 만들게 한다.
    items.retain(|i| {
        site::on_page(i, &input.url) > Some(Strength::Domain)
            || site::website_matches(i)
                .iter()
                .any(|(saved, _)| urls::same_host_ignoring_www(saved, &input.url))
            || text(i, "password") == input.password.expose()
    });
    let saved: Vec<Saved<'_>> = items
        .iter()
        .map(|i| Saved {
            item: &i.id.0,
            username: Some(text(i, "username")).filter(|u| !u.is_empty()),
            password: Some(text(i, "password")).filter(|p| !p.is_empty()),
            draft: i.draft,
        })
        .collect();
    let kind = if input.new_password.is_some() {
        FormKind::Change
    } else {
        FormKind::Login
    };
    let submission = Submission {
        username: Some(input.username.as_str()),
        password: Some(input.password.expose()),
        new_password: input.new_password.as_ref().map(Secret::expose),
        confirm: None,
    };
    let (offer, item) = match decide(kind, &submission, &saved) {
        SaveOffer::Nothing => (Offer::Nothing, None),
        SaveOffer::SaveNew => (Offer::New, None),
        SaveOffer::UpdatePassword { item } => (Offer::Update, Some(ItemId(item))),
        SaveOffer::FinishDraft { item } => (Offer::Finish, Some(ItemId(item))),
    };
    let title = item
        .as_ref()
        .and_then(|id| state.item(id))
        .map_or(page, |i| i.title.clone());
    Ok(Output { offer, item, title })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::apply;
    use crate::model::State;

    #[test]
    fn asks_only_for_what_is_not_saved_yet() {
        let mut state = State::default();
        let offer = |state: &mut State, user: &str, password: &str| {
            apply(
                state,
                &super::SPEC,
                json!({ "url": "https://login.example.com/in", "username": user, "password": password }),
            )
            .map(|o| (o["offer"].clone(), o["title"].clone()))
        };
        assert_eq!(
            offer(&mut state, "octo", "not-real-1"),
            Some((json!("new"), json!("login.example.com")))
        );
        apply(
            &mut state,
            &super::super::save_login::SPEC,
            json!({ "url": "https://login.example.com", "username": "octo", "password": "not-real-1", "title": "Example" }),
        );
        assert_eq!(
            offer(&mut state, "octo", "not-real-1").map(|o| o.0),
            Some(json!("nothing"))
        );
        assert_eq!(
            offer(&mut state, "OCTO", "not-real-2"),
            Some((json!("update"), json!("Example")))
        );
        assert_eq!(
            offer(&mut state, "cat", "not-real-3").map(|o| o.0),
            Some(json!("new"))
        );

        apply(
            &mut state,
            &super::super::never_save::SPEC,
            json!({ "host": "login.example.com" }),
        );
        assert_eq!(
            offer(&mut state, "cat", "not-real-3").map(|o| o.0),
            Some(json!("nothing"))
        );
        apply(
            &mut state,
            &super::super::never_save::SPEC,
            json!({ "host": "login.example.com", "never": false }),
        );
        assert_eq!(
            offer(&mut state, "cat", "not-real-3").map(|o| o.0),
            Some(json!("new"))
        );

        let item = state.items().next().map(|i| i.id.0.clone());
        apply(
            &mut state,
            &super::super::save_login::SPEC,
            json!({ "url": "https://login.example.com", "username": "OCTO", "password": "not-real-2", "item": item }),
        );
        assert_eq!(state.items().count(), 1);
        assert_eq!(
            offer(&mut state, "octo", "not-real-2").map(|o| o.0),
            Some(json!("nothing"))
        );
    }

    #[test]
    fn never_save_ignores_www() {
        let mut state = State::default();
        apply(
            &mut state,
            &super::super::never_save::SPEC,
            json!({ "host": "www.example.com" }),
        );
        let offer = apply(
            &mut state,
            &super::SPEC,
            json!({ "url": "https://www.example.com/in", "username": "octo", "password": "not-real-1" }),
        );
        assert_eq!(offer.map(|o| o["offer"].clone()), Some(json!("nothing")));
    }

    #[test]
    fn sibling_hosts_are_new_accounts() {
        let mut state = State::default();
        apply(
            &mut state,
            &super::super::save_login::SPEC,
            json!({ "url": "https://portal.univ.ac.kr", "username": "2025", "password": "not-real-1" }),
        );
        let offer = apply(
            &mut state,
            &super::SPEC,
            json!({ "url": "https://lms.univ.ac.kr", "username": "2025", "password": "not-real-2" }),
        );
        assert_eq!(offer.map(|o| o["offer"].clone()), Some(json!("new")));
    }
}
