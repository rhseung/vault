use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::layout::{self, Place};
use crate::model::{Effect, ItemId, Section, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub item: ItemId,
    pub label: String,
    pub anchor: Option<String>,
    pub place: Option<Place>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub section: String,
}

#[action(
    id = "item.add-section",
    summary = "Add a section to an item",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let mut item = state
        .item(&input.item)
        .cloned()
        .ok_or_else(|| OpError::NotFound(input.item.clone()))?;
    let spec = layout::spec(&item)?;
    layout::materialize(&mut item, spec);
    let anchor = input
        .anchor
        .as_deref()
        .map(|a| (a, input.place.unwrap_or(Place::After)));
    let mut section = Section::new(layout::section_slot(&item, None, anchor)?);
    section.label = Some(input.label);
    let id = env.fresh_id();
    item.sections.insert(id.clone(), section);
    item.updated_ms = env.now_ms;
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(item))],
        output: Output { section: id },
    })
}
