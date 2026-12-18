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
    if !item.sections.contains_key(&input.section) {
        return Err(OpError::Input);
    }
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
