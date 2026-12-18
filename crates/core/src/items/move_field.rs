use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::layout::{self, Place};
use crate::model::{Effect, ItemId, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub item: ItemId,
    pub field: String,
    // 없으면 섹션 밖으로 옮긴다.
    pub section: Option<String>,
    pub anchor: Option<String>,
    pub place: Option<Place>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {}

#[action(
    id = "item.move-field",
    summary = "Move a field within or between sections",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let mut item = state
        .item(&input.item)
        .cloned()
        .ok_or_else(|| OpError::NotFound(input.item.clone()))?;
    let spec = layout::spec(&item)?;
    layout::materialize(&mut item, spec);
    if !item.fields.contains_key(&input.field) {
        return Err(OpError::UnknownField {
            item_type: spec.id.into(),
            field: input.field,
        });
    }
    if let Some(section) = &input.section
        && !item.sections.contains_key(section)
    {
        return Err(OpError::Input);
    }
    let anchor = input
        .anchor
        .as_deref()
        .map(|a| (a, input.place.unwrap_or(Place::After)));
    let position = layout::slot(&item, spec, Some(&input.field), input.section.as_deref(), anchor)?;
    if let Some(field) = item.fields.get_mut(&input.field) {
        field.section = input.section;
        field.position = Some(position);
    }
    item.updated_ms = env.now_ms;
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(item))],
        output: Output {},
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::{apply, login, put};
    use crate::registry::{Caller, Env};

    #[test]
    fn moves_into_a_section_and_back() {
        let (mut state, id) = login();
        let section = apply(
            &mut state,
            &crate::items::add_section::SPEC,
            json!({ "item": id, "label": "Extra" }),
        );
        let section = section
            .and_then(|o| o["section"].as_str().map(str::to_owned))
            .unwrap_or_default();

        let env = Env::fixed(Caller::Human);
        let moved = super::SPEC.run(
            &state,
            json!({ "item": id, "field": "username", "section": section }),
            &env,
        );
        let effect = moved.ok().and_then(|o| o.effects.into_iter().next());
        let placed = put(effect.as_ref()).and_then(|item| item.fields.get("username")?.section.clone());
        assert_eq!(placed, Some(section));
    }

    #[test]
    fn reorders_after_an_anchor() {
        let (state, id) = login();
        let env = Env::fixed(Caller::Human);
        let moved = super::SPEC.run(
            &state,
            json!({ "item": id, "field": "username", "anchor": "password" }),
            &env,
        );
        let effect = moved.ok().and_then(|o| o.effects.into_iter().next());
        assert_eq!(
            crate::items::test_support::fields_in_order(effect.as_ref()),
            ["비밀번호", "아이디"]
        );
    }
}
