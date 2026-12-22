use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::layout;
use crate::model::{Effect, Field, ItemId, Secret, State};
use crate::registry::{Change, Env, OpError};

pub const COLORS: [&str; 7] = ["red", "orange", "yellow", "green", "blue", "indigo", "purple"];

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
    pub title: Option<String>,
    // 주면 태그 전체를 이것으로 바꾼다.
    pub tags: Option<Vec<String>>,
    // false로 주면 초안을 정식 항목으로 바꾼다.
    pub draft: Option<bool>,
    pub favorite: Option<bool>,
    // 아이콘 색. 빈 문자열이면 기본 색으로 돌린다.
    pub color: Option<String>,
    // emoji:, app:, site:, image: 중 하나. 빈 문자열이면 기본 아이콘으로 돌린다.
    pub icon: Option<String>,
    #[serde(default)]
    pub fields: BTreeMap<String, Secret>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: ItemId,
    pub changed: Vec<String>,
}

#[action(
    id = "item.edit",
    summary = "Change an item's title, tags, favorite, icon, icon color and field values",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let mut item = state
        .item(&input.id)
        .cloned()
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    let spec = layout::spec(&item)?;
    layout::materialize(&mut item, spec);
    let mut changed = Vec::new();
    if let Some(title) = input.title
        && title != item.title
    {
        item.title = title;
        changed.push("title".to_owned());
    }
    if let Some(tags) = input.tags {
        let before = item.tags.clone();
        item.set_tags(tags);
        if item.tags != before {
            changed.push("tags".to_owned());
        }
    }
    if let Some(draft) = input.draft
        && draft != item.draft
    {
        item.draft = draft;
        changed.push("draft".to_owned());
    }
    if let Some(favorite) = input.favorite
        && favorite != item.favorite
    {
        item.favorite = favorite;
        changed.push("favorite".to_owned());
    }
    if let Some(color) = input.color {
        let color = (!color.is_empty()).then_some(color);
        if color.as_deref().is_some_and(|c| !COLORS.contains(&c)) {
            return Err(OpError::Input);
        }
        if color != item.color {
            item.color = color;
            changed.push("color".to_owned());
        }
    }
    if let Some(icon) = input.icon {
        let icon = (!icon.is_empty()).then_some(icon);
        if icon
            .as_deref()
            .is_some_and(|i| super::site_icon::choice(i).is_none())
        {
            return Err(OpError::Input);
        }
        if icon != item.icon {
            item.icon = icon;
            changed.push("icon".to_owned());
        }
    }
    for (id, value) in input.fields {
        if !item.fields.contains_key(&id) && spec.field(&id).is_some() {
            item.fields.insert(id.clone(), Field::new(""));
        }
        let field = item.fields.get_mut(&id).ok_or_else(|| OpError::UnknownField {
            item_type: spec.id.into(),
            field: id.clone(),
        })?;
        if field.value != value {
            field.value = value;
            changed.push(id);
        }
    }
    if changed.is_empty() {
        return Ok(Change {
            effects: Vec::new(),
            output: Output {
                id: input.id,
                changed,
            },
        });
    }
    item.updated_ms = env.now_ms;
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(item))],
        output: Output {
            id: input.id,
            changed,
        },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::model::{Effect, State};
    use crate::registry::{Caller, Env};

    #[test]
    fn edits_title_and_values_and_skips_no_ops() {
        let mut state = State::default();
        let env = Env::fixed(Caller::Human);
        let created = crate::items::create::SPEC.run(
            &state,
            json!({ "type": "login", "title": "GitHub", "fields": { "username": "octo" } }),
            &env,
        );
        let effects = created.map_or_default(|o| o.effects);
        let Some(Effect::PutItem(item)) = effects.first() else {
            unreachable!("create should put an item");
        };
        let id = item.id.0.clone();
        state.apply(&effects[0]);
        let edited = super::SPEC.run(
            &state,
            json!({ "id": id, "title": "GitHub work", "fields": { "username": "octo", "password": "new" } }),
            &env,
        );
        let output = edited.map_or_default(|o| o.output);
        assert_eq!(output["changed"], json!(["title", "password"]));
        let same = super::SPEC.run(
            &state,
            json!({ "id": id, "fields": { "username": "octo" } }),
            &env,
        );
        assert!(same.is_ok_and(|o| o.effects.is_empty()));
    }

    #[test]
    fn colors_come_from_the_palette() {
        let mut state = State::default();
        let env = Env::fixed(Caller::Human);
        let created =
            crate::items::create::SPEC.run(&state, json!({ "type": "login", "title": "GitHub" }), &env);
        let effects = created.map_or_default(|o| o.effects);
        let Some(Effect::PutItem(item)) = effects.first() else {
            unreachable!("create should put an item");
        };
        let id = item.id.0.clone();
        state.apply(&effects[0]);
        let painted = super::SPEC.run(&state, json!({ "id": id, "color": "blue" }), &env);
        let effects = painted.map_or_default(|o| o.effects);
        let Some(Effect::PutItem(item)) = effects.first() else {
            unreachable!("color should put the item");
        };
        assert_eq!(item.color.as_deref(), Some("blue"));
        state.apply(&effects[0]);
        let listed = crate::items::list::SPEC.run(&state, json!({}), &env);
        assert_eq!(
            listed.map_or_default(|o| o.output["items"][0]["color"].clone()),
            json!("blue")
        );
        let cleared = super::SPEC.run(&state, json!({ "id": id, "color": "" }), &env);
        let effects = cleared.map_or_default(|o| o.effects);
        assert!(matches!(effects.first(), Some(Effect::PutItem(item)) if item.color.is_none()));
        let unknown = super::SPEC.run(&state, json!({ "id": id, "color": "#FF0000" }), &env);
        assert!(unknown.is_err());
    }

    #[test]
    fn drafts_stay_out_of_the_list_until_finished() {
        let mut state = State::default();
        let env = Env::fixed(Caller::Human);
        let created = crate::items::create::SPEC.run(
            &state,
            json!({ "type": "login", "title": "example.com", "fields": { "password": "fake-generated" }, "draft": true }),
            &env,
        );
        for effect in created.map_or_default(|o| o.effects) {
            state.apply(&effect);
        }
        let list = |state: &State, drafts: bool| {
            crate::items::list::SPEC
                .run(state, json!({ "drafts": drafts }), &env)
                .map_or_default(|o| o.output["items"].as_array().map_or(0, Vec::len))
        };
        assert_eq!((list(&state, false), list(&state, true)), (0, 1));
        let Some(id) = state.items().next().map(|i| i.id.0.clone()) else {
            unreachable!("the draft was saved");
        };
        let finished = super::SPEC.run(&state, json!({ "id": id, "draft": false }), &env);
        for effect in finished.map_or_default(|o| o.effects) {
            state.apply(&effect);
        }
        assert_eq!((list(&state, false), list(&state, true)), (1, 0));
    }
}
