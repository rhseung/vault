use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::layout;
use crate::model::{ItemId, Secret, State};
use crate::registry::{Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
    // 비우면 숨김 필드 전부.
    pub field: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: ItemId,
    pub values: BTreeMap<String, Secret>,
}

#[query(
    id = "item.reveal",
    summary = "Show an item's concealed values",
    access = "reveal"
)]
pub fn run(state: &State, input: Input, _env: &Env) -> Result<Output, OpError> {
    let item = state
        .item(&input.id)
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    let spec = layout::spec(item)?;
    let fields = layout::ordered(item, spec);
    if let Some(wanted) = &input.field
        && !fields.iter().any(|f| f.id == wanted)
    {
        return Err(OpError::UnknownField {
            item_type: spec.id.into(),
            field: wanted.clone(),
        });
    }
    let values = fields
        .into_iter()
        .filter(|f| match &input.field {
            Some(wanted) => f.id == wanted,
            None => f.concealed,
        })
        .map(|f| (f.id.to_owned(), f.field.value.clone()))
        .collect();
    Ok(Output { id: input.id, values })
}
