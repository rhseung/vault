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
    pub label: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {}

#[action(id = "item.edit-section", summary = "Rename a section", access = "write")]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let mut item = state
        .item(&input.item)
        .cloned()
        .ok_or_else(|| OpError::NotFound(input.item.clone()))?;
    let spec = layout::spec(&item)?;
    layout::materialize(&mut item, spec);
    layout::ensure_section(&mut item, spec, &input.section)?;
    let section = item.sections.get_mut(&input.section).ok_or(OpError::Input)?;
    section.label = Some(input.label);
    item.updated_ms = env.now_ms;
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(item))],
        output: Output {},
    })
}
