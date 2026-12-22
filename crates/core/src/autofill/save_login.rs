use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::site;
use crate::import::draft::host;
use crate::items::structured::text;
use crate::items::{create, edit};
use crate::model::{ItemId, Secret, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub url: String,
    pub username: String,
    pub password: Secret,
    pub title: Option<String>,
    pub item: Option<ItemId>,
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
    if let Some(id) = input.item.clone() {
        return update(state, &id, input, env);
    }
    // 같은 아이디의 항목이 있으면 비밀번호만 바꾼다. 옛 비밀번호는 필드 기록에 남는다.
    let existing = site::save_candidates(state, &input.url, input.password.expose())
        .into_iter()
        .filter(|i| !i.draft)
        .find(|i| text(i, "username") == input.username);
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

// 저장 배너가 고른 항목을 고친다. 초안이면 아이디를 채우고 초안에서 꺼낸다.
fn update(state: &State, id: &ItemId, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let item = state
        .item(id)
        .filter(|i| i.in_use() && i.item_type == "login")
        .filter(|i| {
            site::on_page(i, &input.url).is_some()
                || site::same_host(i, &input.url)
                || site::under_host(i, &input.url)
        })
        .ok_or_else(|| OpError::NotFound(id.clone()))?;
    let mut fields = BTreeMap::from([("password".to_owned(), input.password)]);
    if text(item, "username").is_empty() && !input.username.is_empty() {
        fields.insert("username".to_owned(), Secret::new(input.username));
    }
    let edited = edit::run(
        state,
        edit::Input {
            id: id.clone(),
            title: input.title,
            tags: None,
            draft: item.draft.then_some(false),
            favorite: None,
            color: None,
            icon: None,
            fields,
        },
        env,
    )?;
    Ok(Change {
        effects: edited.effects,
        output: Output {
            item: id.clone(),
            created: false,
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
