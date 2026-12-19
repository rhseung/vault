use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::layout;
use crate::model::{Effect, ItemId, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub item: ItemId,
    pub section: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub removed_fields: usize,
}

#[action(
    id = "item.remove-section",
    summary = "Remove a section and the fields in it",
    access = "destroy"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let mut item = state
        .item(&input.item)
        .cloned()
        .ok_or_else(|| OpError::NotFound(input.item.clone()))?;
    let spec = layout::spec(&item)?;
    layout::materialize(&mut item, spec);
    if item.sections.remove(&input.section).is_none() {
        return Err(OpError::Input);
    }
    let before = item.fields.len();
    item.fields
        .retain(|_, f| f.section.as_deref() != Some(input.section.as_str()));
    let removed_fields = before - item.fields.len();
    item.updated_ms = env.now_ms;
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(item))],
        output: Output { removed_fields },
    })
}
