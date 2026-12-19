use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::layout;
use crate::model::{Effect, Field, Item, ItemId, Secret, State};
use crate::registry::{self, Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    #[serde(rename = "type")]
    pub item_type: String,
    pub title: String,
    #[serde(default)]
    pub fields: BTreeMap<String, Secret>,
    #[serde(default)]
    pub draft: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: ItemId,
}

#[action(id = "item.create", summary = "Create an item", access = "write")]
pub fn run(_state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let spec = registry::item_type(&input.item_type)
        .ok_or_else(|| OpError::UnknownItemType(input.item_type.clone()))?;
    if let Some(field) = input.fields.keys().find(|f| spec.field(f).is_none()) {
        return Err(OpError::UnknownField {
            item_type: spec.id.into(),
            field: field.clone(),
        });
    }
    let id = ItemId(env.fresh_id());
    let mut item = Item::new(id.clone(), spec.id, input.title, env.now_ms);
    item.draft = input.draft;
    item.fields = input
        .fields
        .into_iter()
        .map(|(id, value)| {
            let mut field = Field::new("");
            field.value = value;
            (id, field)
        })
        .collect();
    layout::materialize(&mut item, spec);
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(item))],
        output: Output { id },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::model::{Effect, State};
    use crate::registry::{Caller, Env, OpError};

    #[test]
    fn creates_one_item() {
        let input = json!({ "type": "login", "title": "GitHub", "fields": { "username": "octo" } });
        let outcome = super::SPEC.run(&State::default(), input, &Env::fixed(Caller::Human));
        let effects = outcome.map_or_default(|o| o.effects);
        assert!(matches!(effects.as_slice(), [Effect::PutItem(item)] if item.title == "GitHub"));
    }

    #[test]
    fn rejects_fields_the_type_does_not_have() {
        let input = json!({ "type": "card", "title": "Card", "fields": { "password": "x" } });
        let outcome = super::SPEC.run(&State::default(), input, &Env::fixed(Caller::Human));
        assert!(matches!(outcome, Err(OpError::UnknownField { .. })));
    }

    #[test]
    fn agents_need_approval() {
        let input = json!({ "type": "login", "title": "GitHub" });
        let env = Env::fixed(Caller::Agent {
            name: "claude-code".into(),
        });
        let outcome = super::SPEC.run(&State::default(), input, &env);
        assert!(matches!(outcome, Err(OpError::NeedsApproval(_))));
    }
}
