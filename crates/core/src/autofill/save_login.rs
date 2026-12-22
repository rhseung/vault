use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::site;
use crate::import::draft::host;
use crate::items::structured::text;
use crate::items::{create, edit};
use crate::model::{Item, ItemId, Secret, State};
use crate::registry::{Change, Env, OpError};
use crate::urls::{self, Strength, UrlMatch};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub url: String,
    pub username: String,
    pub password: Secret,
    pub title: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub item: ItemId,
    pub created: bool,
    pub changed: bool,
}

#[action(
    id = "autofill.save-login",
    summary = "Save the user name and password a page was signed in with",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let page = host(&input.url);
    // 열기 버튼이 바로 쓰이도록 스킴까지 저장한다. 경로는 로그인 화면마다 달라 남기지 않는다.
    let origin = url::Url::parse(input.url.trim())
        .ok()
        .map(|u| u.origin())
        .filter(url::Origin::is_tuple)
        .map_or_else(|| page.clone(), |o| o.ascii_serialization());
    if page.is_empty() || input.password.expose().is_empty() {
        return Err(OpError::Invalid("a page and a password are needed".into()));
    }
    // 같은 아이디의 항목이 있으면 비밀번호만 바꾼다. 옛 비밀번호는 필드 기록에 남는다.
    // 도메인만 같은 항목(portal.univ.ac.kr과 lms.univ.ac.kr)은 비밀번호가 다를 수 있어 덮지 않고 새로 만든다.
    // 저장 제안은 로그인 다음 페이지에서 오므로 "주소 전체"나 "제안 안 함" 항목도 호스트가 같으면 후보로 본다.
    // 저장한 호스트의 하위 도메인 페이지(naver.com 항목, nid.naver.com 로그인)도 같은 사이트로 보되 같은 호스트보다 뒤에 고른다.
    // 같은 호스트를 맨 먼저 본다. 주소 전체 항목은 강도가 없어도 상위 도메인 항목보다 앞선다.
    let same_host = |i: &Item| {
        site::website_matches(i)
            .iter()
            .any(|(saved, _)| urls::same_host_ignoring_www(saved, &input.url))
    };
    let under_host = |i: &Item| {
        site::website_matches(i)
            .iter()
            .any(|(saved, mode)| *mode == UrlMatch::Domain && urls::page_under_saved_host(saved, &input.url))
    };
    let existing = state
        .items()
        .filter(|i| i.in_use() && !i.draft && i.item_type == "login")
        .filter(|i| text(i, "username") == input.username)
        .filter(|i| {
            let strength = site::on_page(i, &input.url);
            strength > Some(Strength::Domain)
                || same_host(i)
                || under_host(i)
                || (strength.is_some() && text(i, "password") == input.password.expose())
        })
        .max_by_key(|i| (same_host(i), site::on_page(i, &input.url), under_host(i)));
    if let Some(item) = existing {
        if text(item, "password") == input.password.expose() {
            return Ok(Change {
                effects: Vec::new(),
                output: Output {
                    item: item.id.clone(),
                    created: false,
                    changed: false,
                },
            });
        }
        let edited = edit::run(
            state,
            edit::Input {
                id: item.id.clone(),
                title: None,
                tags: None,
                draft: None,
                favorite: None,
                color: None,
                icon: None,
                fields: BTreeMap::from([("password".to_owned(), input.password)]),
            },
            env,
        )?;
        return Ok(Change {
            effects: edited.effects,
            output: Output {
                item: item.id.clone(),
                created: false,
                changed: true,
            },
        });
    }
    let made = create::run(
        state,
        create::Input {
            item_type: "login".into(),
            title: input.title.unwrap_or_else(|| page.clone()),
            fields: BTreeMap::from([
                ("username".to_owned(), Secret::new(input.username)),
                ("password".to_owned(), input.password),
                ("website".to_owned(), Secret::new(origin)),
            ]),
            draft: false,
        },
        env,
    )?;
    Ok(Change {
        effects: made.effects,
        output: Output {
            item: made.output.id,
            created: true,
            changed: true,
        },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::apply;
    use crate::model::State;

    #[test]
    fn saves_once_and_updates_the_password_later() {
        let mut state = State::default();
        let first = apply(
            &mut state,
            &super::SPEC,
            json!({ "url": "https://login.example.com/in", "username": "octo", "password": "not-real-1" }),
        );
        assert_eq!(first.as_ref().map(|o| o["created"].clone()), Some(json!(true)));
        let accounts = apply(
            &mut state,
            &super::super::site_accounts::SPEC,
            json!({ "url": "https://example.net" }),
        );
        assert!(accounts.is_none_or(|o| o["accounts"].as_array().map(Vec::len) == Some(0)));
        let accounts = apply(
            &mut state,
            &super::super::site_accounts::SPEC,
            json!({ "url": "https://app.login.example.com" }),
        );
        assert_eq!(
            accounts.map(|o| o["accounts"][0]["user"].clone()),
            Some(json!("octo"))
        );
        let same = apply(
            &mut state,
            &super::SPEC,
            json!({ "url": "https://login.example.com", "username": "octo", "password": "not-real-1" }),
        );
        assert_eq!(same.map(|o| o["changed"].clone()), Some(json!(false)));
        let changed = apply(
            &mut state,
            &super::SPEC,
            json!({ "url": "https://login.example.com", "username": "octo", "password": "not-real-2" }),
        );
        assert_eq!(changed.map(|o| o["created"].clone()), Some(json!(false)));
        assert_eq!(state.items().count(), 1);
        assert_eq!(
            state
                .items()
                .next()
                .map(|i| i.fields["website"].value.expose().to_owned()),
            Some("https://login.example.com".to_owned())
        );

        let id = first.map_or_default(|o| o["item"].clone());
        apply(
            &mut state,
            &crate::items::add_field::SPEC,
            json!({ "item": id, "kind": "url", "label": "웹사이트", "value": "https://example.org" }),
        );
        let accounts = apply(
            &mut state,
            &super::super::site_accounts::SPEC,
            json!({ "url": "https://www.example.org/sign-in" }),
        );
        assert_eq!(
            accounts.map(|o| o["accounts"][0]["user"].clone()),
            Some(json!("octo"))
        );
    }

    #[test]
    fn sibling_hosts_with_other_passwords_get_their_own_item() {
        let mut state = State::default();
        apply(
            &mut state,
            &super::SPEC,
            json!({ "url": "https://portal.univ.ac.kr", "username": "2025", "password": "not-real-1" }),
        );
        let lms = apply(
            &mut state,
            &super::SPEC,
            json!({ "url": "https://lms.univ.ac.kr", "username": "2025", "password": "not-real-2" }),
        );
        assert_eq!(lms.map(|o| o["created"].clone()), Some(json!(true)));
        assert_eq!(state.items().count(), 2);
    }

    #[test]
    fn www_and_bare_host_are_the_same_login() {
        let mut state = State::default();
        apply(
            &mut state,
            &super::SPEC,
            json!({ "url": "https://instagram.com", "username": "octo", "password": "not-real-1" }),
        );
        let changed = apply(
            &mut state,
            &super::SPEC,
            json!({ "url": "https://www.instagram.com/accounts", "username": "octo", "password": "not-real-2" }),
        );
        assert_eq!(changed.map(|o| o["created"].clone()), Some(json!(false)));
        assert_eq!(state.items().count(), 1);
    }

    #[test]
    fn the_same_host_wins_over_a_shared_credentials_site() {
        let mut state = State::default();
        apply(
            &mut state,
            &super::SPEC,
            json!({ "url": "https://instagram.com", "username": "octo", "password": "not-real-1" }),
        );
        apply(
            &mut state,
            &super::SPEC,
            json!({ "url": "https://threads.net", "username": "octo", "password": "not-real-9" }),
        );
        let changed = apply(
            &mut state,
            &super::SPEC,
            json!({ "url": "https://www.instagram.com", "username": "octo", "password": "not-real-2" }),
        );
        assert_eq!(changed.map(|o| o["created"].clone()), Some(json!(false)));
        assert_eq!(state.items().count(), 2);
    }

    #[test]
    fn exact_and_never_logins_still_get_their_password_updated() {
        for mode in ["exact", "never"] {
            let mut state = State::default();
            let first = apply(
                &mut state,
                &super::SPEC,
                json!({ "url": "https://example.com/login", "username": "octo", "password": "not-real-1" }),
            );
            let id = first.map_or_default(|o| o["item"].clone());
            apply(
                &mut state,
                &crate::items::edit_field::SPEC,
                json!({ "item": id, "field": "website", "value": "https://example.com/login", "url_match": mode }),
            );
            let changed = apply(
                &mut state,
                &super::SPEC,
                json!({ "url": "https://example.com/home", "username": "octo", "password": "not-real-2" }),
            );
            assert_eq!(
                changed.map(|o| o["created"].clone()),
                Some(json!(false)),
                "{mode}"
            );
            assert_eq!(state.items().count(), 1, "{mode}");
        }
    }

    #[test]
    fn a_subdomain_page_updates_the_parent_host_login() {
        let mut state = State::default();
        apply(
            &mut state,
            &super::SPEC,
            json!({ "url": "https://naver.com", "username": "octo", "password": "not-real-1" }),
        );
        let changed = apply(
            &mut state,
            &super::SPEC,
            json!({ "url": "https://nid.naver.com/login", "username": "octo", "password": "not-real-2" }),
        );
        assert_eq!(changed.map(|o| o["created"].clone()), Some(json!(false)));
        assert_eq!(state.items().count(), 1);
    }

    #[test]
    fn an_exact_same_host_login_beats_a_parent_domain_login() {
        let mut state = State::default();
        let admin = apply(
            &mut state,
            &super::SPEC,
            json!({ "url": "https://admin.example.com/login", "username": "octo", "password": "not-real-2" }),
        );
        let id = admin.map_or_default(|o| o["item"].clone());
        apply(
            &mut state,
            &crate::items::edit_field::SPEC,
            json!({ "item": id, "field": "website", "value": "https://admin.example.com/login", "url_match": "exact" }),
        );
        apply(
            &mut state,
            &super::SPEC,
            json!({ "url": "https://example.com", "username": "octo", "password": "not-real-1" }),
        );
        assert_eq!(state.items().count(), 2);
        let changed = apply(
            &mut state,
            &super::SPEC,
            json!({ "url": "https://admin.example.com/home", "username": "octo", "password": "not-real-3" }),
        );
        assert_eq!(changed.map(|o| o["item"].clone()), Some(id));
        assert_eq!(state.items().count(), 2);
    }

    #[test]
    fn a_host_only_parent_login_is_left_alone_by_its_subdomains() {
        let mut state = State::default();
        let first = apply(
            &mut state,
            &super::SPEC,
            json!({ "url": "https://example.com", "username": "octo", "password": "not-real-1" }),
        );
        let id = first.map_or_default(|o| o["item"].clone());
        apply(
            &mut state,
            &crate::items::edit_field::SPEC,
            json!({ "item": id, "field": "website", "value": "https://example.com", "url_match": "host" }),
        );
        let admin = apply(
            &mut state,
            &super::SPEC,
            json!({ "url": "https://admin.example.com", "username": "octo", "password": "not-real-2" }),
        );
        assert_eq!(admin.map(|o| o["created"].clone()), Some(json!(true)));
        assert_eq!(state.items().count(), 2);
    }
}
