use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::layout;
use crate::model::{Effect, Field, ItemId, Secret, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
    pub title: Option<String>,
    // 주면 태그 전체를 이것으로 바꾼다.
    pub tags: Option<Vec<String>>,
    pub favorite: Option<bool>,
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
    summary = "Change an item's title, tags, favorite and field values",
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
    if let Some(favorite) = input.favorite
        && favorite != item.favorite
    {
        item.favorite = favorite;
        changed.push("favorite".to_owned());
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
}
