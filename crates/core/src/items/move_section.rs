use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::layout::{self, Place};
use crate::model::{Effect, ItemId, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub item: ItemId,
    pub section: String,
    pub anchor: Option<String>,
    pub place: Option<Place>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {}

#[action(id = "item.move-section", summary = "Move a section", access = "write")]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let mut item = state
        .item(&input.item)
        .cloned()
        .ok_or_else(|| OpError::NotFound(input.item.clone()))?;
    let spec = layout::spec(&item)?;
    layout::materialize(&mut item, spec);
    layout::ensure_section(&mut item, spec, &input.section)?;
    let anchor = input
        .anchor
        .as_deref()
        .map(|a| (a, input.place.unwrap_or(Place::After)));
    let position = layout::section_slot(&item, Some(&input.section), anchor)?;
    if let Some(section) = item.sections.get_mut(&input.section) {
        section.position = position;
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

    use crate::items::test_support::{apply, login};
    use crate::registry::{Caller, Env, OpError};

    #[test]
    fn opens_an_unused_template_section() {
        let (mut state, id) = login();
        let input = json!({ "item": id, "section": "two-factor" });
        assert!(apply(&mut state, &super::SPEC, input).is_some());
        assert!(
            state
                .item(&id)
                .is_some_and(|i| i.sections.contains_key("two-factor"))
        );
        let unknown = json!({ "item": id, "section": "nope" });
        let outcome = super::SPEC.run(&state, unknown, &Env::fixed(Caller::Human));
        assert!(matches!(outcome, Err(OpError::Input)));
    }
}
