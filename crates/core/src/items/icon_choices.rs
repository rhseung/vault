use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::site_icon;
use crate::autofill::universal_memory;
use crate::model::{ItemId, State};
use crate::registry::{Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub sites: Vec<String>,
    // 유니버설 자동완성이 이 항목을 기억한 앱의 번들 ID.
    pub apps: Vec<String>,
    pub icon: Option<String>,
}

#[query(
    id = "item.icon-choices",
    summary = "List the websites and apps an item's icon can come from",
    access = "read"
)]
pub fn run(state: &State, input: Input, _env: &Env) -> Result<Output, OpError> {
    let item = state
        .item(&input.id)
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    Ok(Output {
        sites: site_icon::sites(item),
        apps: universal_memory::all(state)
            .into_iter()
            .filter(|memory| memory.items.contains(&item.id))
            .map(|memory| memory.app)
            .collect(),
        icon: item.icon.clone(),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::test_support::apply;
    use super::super::{create, edit, list};
    use crate::model::State;

    #[test]
    fn lists_every_website_once_and_takes_a_picked_icon() {
        let mut state = State::default();
        let created = apply(
            &mut state,
            &create::SPEC,
            json!({ "type": "login", "title": "GitHub", "fields": { "website": "https://github.com/login" } }),
        );
        let id = created.map_or_default(|o| o["id"].clone());
        assert!(apply(&mut state, &edit::SPEC, json!({ "id": id, "icon": "emoji:abc" })).is_none());
        assert!(
            apply(
                &mut state,
                &edit::SPEC,
                json!({ "id": id, "icon": "site:192.168.0.1" })
            )
            .is_none()
        );
        assert!(
            apply(
                &mut state,
                &edit::SPEC,
                json!({ "id": id, "icon": "site:gist.github.com" })
            )
            .is_some()
        );
        let out = apply(&mut state, &super::SPEC, json!({ "id": id })).unwrap_or_default();
        assert_eq!(out["sites"], json!(["github.com"]));
        assert_eq!(out["icon"], json!("site:gist.github.com"));
        let items = apply(&mut state, &list::SPEC, json!({})).unwrap_or_default();
        assert_eq!(items["items"][0]["site"], json!("gist.github.com"));
        assert!(items["items"][0].get("icon").is_none());
        apply(&mut state, &edit::SPEC, json!({ "id": id, "icon": "emoji:🔑" }));
        let items = apply(&mut state, &list::SPEC, json!({})).unwrap_or_default();
        assert_eq!(items["items"][0]["icon"], json!("emoji:🔑"));
        assert_eq!(items["items"][0]["site"], json!("github.com"));
    }
}
