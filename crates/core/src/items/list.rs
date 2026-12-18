use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::{fill, layout};
use crate::model::{ItemId, State};
use crate::registry::{Env, OpError};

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
    pub trashed_ms: Option<u64>,
    pub updated_ms: u64,
}

#[query(
    id = "item.list",
    summary = "List items by type or text, without values",
    access = "read"
)]
pub fn run(state: &State, input: Input, _env: &Env) -> Result<Output, OpError> {
    let query = input.query.as_deref().map(str::to_lowercase);
    let mut items: Vec<Summary> = state
        .items()
        .filter(|item| item.trashed_ms.is_some() == input.trashed)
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
            trashed_ms: item.trashed_ms,
            updated_ms: item.updated_ms,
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

fn subtitle(item: &crate::model::Item) -> Option<String> {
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
}
