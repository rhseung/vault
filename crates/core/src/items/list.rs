use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::{fill, layout};
use crate::import::draft::host;
use crate::model::{Item, ItemId, State};
use crate::registry::{Env, FieldKind, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    #[serde(rename = "type")]
    pub item_type: Option<String>,
    // 제목과 숨기지 않은 필드 값에서 찾는다. 대소문자는 가리지 않는다.
    pub query: Option<String>,
    pub tag: Option<String>,
    // true면 휴지통만, 아니면 휴지통 밖만.
    #[serde(default)]
    pub trashed: bool,
    // true면 초안만, 아니면 초안 밖만.
    #[serde(default)]
    pub drafts: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub items: Vec<Summary>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Summary {
    pub id: ItemId,
    #[serde(rename = "type")]
    pub item_type: String,
    pub title: String,
    // 목록 두 번째 줄. 숨기지 않은 필드 중 처음으로 값이 있는 것.
    pub subtitle: Option<String>,
    pub tags: Vec<String>,
    pub favorite: bool,
    pub color: Option<String>,
    pub two_factor: bool,
    // 다른 항목과 같은 비밀번호를 쓰거나 비밀번호가 짧다. 값은 내보내지 않고 표시만 한다.
    pub at_risk: bool,
    pub trashed_ms: Option<u64>,
    pub updated_ms: u64,
    // 첫 웹사이트 필드의 호스트. 앱이 이 호스트에서 파비콘을 직접 받아 아이콘으로 쓴다.
    pub website: Option<String>,
}

#[query(
    id = "item.list",
    summary = "List items by type or text, without values",
    access = "read"
)]
pub fn run(state: &State, input: Input, _env: &Env) -> Result<Output, OpError> {
    let query = input.query.as_deref().map(str::to_lowercase);
    let mut reuse: BTreeMap<&str, usize> = BTreeMap::new();
    for item in state.items().filter(|item| item.trashed_ms.is_none()) {
        for password in passwords(item) {
            *reuse.entry(password).or_default() += 1;
        }
    }
    let mut items: Vec<Summary> = state
        .items()
        .filter(|item| item.trashed_ms.is_some() == input.trashed && item.draft == input.drafts)
        .filter(|item| input.item_type.as_ref().is_none_or(|t| &item.item_type == t))
        .filter(|item| {
            input
                .tag
                .as_ref()
                .is_none_or(|tag| item.tags.iter().any(|t| t.eq_ignore_ascii_case(tag)))
        })
        .filter(|item| {
            query.as_ref().is_none_or(|q| {
                item.title.to_lowercase().contains(q)
                    || layout::spec(item).is_ok_and(|spec| {
                        layout::ordered(item, spec).iter().any(|f| {
                            !f.concealed
                                && fill::visible(f.kind, f.field.value.expose())
                                    .to_lowercase()
                                    .contains(q)
                        })
                    })
            })
        })
        .map(|item| Summary {
            id: item.id.clone(),
            item_type: item.item_type.clone(),
            title: item.title.clone(),
            subtitle: subtitle(item),
            tags: item.tags.clone(),
            favorite: item.favorite,
            color: item.color.clone(),
            two_factor: layout::spec(item).is_ok_and(|spec| {
                layout::ordered(item, spec)
                    .iter()
                    .any(|f| f.kind == FieldKind::Totp && !f.field.value.expose().is_empty())
            }),
            at_risk: passwords(item).any(|p| super::health::weak(p) || reuse.get(p).is_some_and(|n| *n > 1)),
            trashed_ms: item.trashed_ms,
            updated_ms: item.updated_ms,
            website: website(item),
        })
        .collect();
    items.sort_by(|a, b| {
        a.title
            .to_lowercase()
            .cmp(&b.title.to_lowercase())
            .then_with(|| a.id.0.cmp(&b.id.0))
    });
    Ok(Output { items })
}

fn passwords(item: &Item) -> impl Iterator<Item = &str> {
    item.fields
        .iter()
        .filter(move |(id, field)| {
            let kind = field.kind.as_deref().and_then(|k| k.parse().ok()).or_else(|| {
                layout::spec(item)
                    .ok()
                    .and_then(|spec| spec.field(id))
                    .map(|f| f.kind)
            });
            kind == Some(FieldKind::Password)
        })
        .map(|(_, field)| field.value.expose())
        .filter(|value| !value.is_empty())
}

fn website(item: &Item) -> Option<String> {
    let spec = layout::spec(item).ok()?;
    layout::ordered(item, spec)
        .into_iter()
        .filter(|f| f.kind == FieldKind::Url)
        .map(|f| host(f.field.value.expose()))
        .find(|h| h.contains('.'))
}

fn subtitle(item: &Item) -> Option<String> {
    let spec = layout::spec(item).ok()?;
    layout::ordered(item, spec)
        .into_iter()
        .filter(|f| !f.concealed)
        .map(|f| {
            let raw = f.field.value.expose();
            fill::display(f.kind, raw)
                .into_iter()
                .next()
                .unwrap_or_else(|| fill::visible(f.kind, raw))
        })
        .find(|text| !text.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::model::State;
    use crate::registry::{Caller, Env};

    #[test]
    fn finds_items_without_matching_concealed_values() {
        let mut state = State::default();
        let mut env = Env::fixed(Caller::Human);
        for (seed, (title, password)) in [("GitHub", "hunter2"), ("Stripe", "sk_live")]
            .into_iter()
            .enumerate()
        {
            env.seed = [u8::try_from(seed).unwrap_or_default(); 16];
            let input = json!({ "type": "login", "title": title, "fields": { "username": "octo", "password": password } });
            let outcome = crate::items::create::SPEC.run(&state, input, &env);
            for effect in outcome.map_or_default(|o| o.effects) {
                state.apply(&effect);
            }
        }
        let list = |q: &str| {
            super::SPEC
                .run(&state, json!({ "query": q }), &env)
                .map_or_default(|o| o.output["items"].as_array().map_or(0, Vec::len))
        };
        assert_eq!(list("git"), 1);
        assert_eq!(list("octo"), 2);
        assert_eq!(list("hunter2"), 0);
        let subtitle = super::SPEC
            .run(&state, json!({ "query": "git" }), &env)
            .map_or_default(|o| o.output["items"][0]["subtitle"].clone());
        assert_eq!(subtitle, json!("octo"));
    }

    #[test]
    fn flags_favorites_two_factor_and_risky_passwords() {
        let mut state = State::default();
        for (title, password, otp) in [
            (
                "GitHub",
                "same-long-password",
                "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP",
            ),
            ("Stripe", "same-long-password", ""),
            ("Toss", "short", ""),
            ("Kakao", "unique-and-long-enough", ""),
        ] {
            let input =
                json!({ "type": "login", "title": title, "fields": { "password": password, "otp": otp } });
            crate::items::test_support::apply(&mut state, &crate::items::create::SPEC, input);
        }
        let list = crate::items::test_support::apply(&mut state, &super::SPEC, json!({})).unwrap_or_default();
        let flag = |title: &str, key: &str| {
            list["items"]
                .as_array()
                .and_then(|items| items.iter().find(|i| i["title"] == title))
                .is_some_and(|i| i[key] == true)
        };
        assert!(flag("GitHub", "two_factor") && !flag("Stripe", "two_factor"));
        assert!(flag("GitHub", "at_risk") && flag("Stripe", "at_risk") && flag("Toss", "at_risk"));
        assert!(!flag("Kakao", "at_risk"));
        assert!(!list.to_string().contains("same-long-password"));
    }
    #[test]
    fn exposes_the_first_website_host_for_icons() {
        let mut state = State::default();
        for (title, website) in [("GitHub", "https://www.github.com/login"), ("Note", "")] {
            let input = json!({ "type": "login", "title": title, "fields": { "website": website } });
            crate::items::test_support::apply(&mut state, &crate::items::create::SPEC, input);
        }
        let list = crate::items::test_support::apply(&mut state, &super::SPEC, json!({})).unwrap_or_default();
        let website = |title: &str| {
            list["items"]
                .as_array()
                .and_then(|items| items.iter().find(|i| i["title"] == title))
                .map(|i| i["website"].clone())
        };
        assert_eq!(website("GitHub"), Some(json!("github.com")));
        assert_eq!(website("Note"), Some(json!(null)));
    }
}
