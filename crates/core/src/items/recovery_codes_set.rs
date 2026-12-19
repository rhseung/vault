use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::{layout, structured};
use crate::model::{Effect, ItemId, RecoveryCodes, Secret, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
    /// Pasted text, the text of a .txt file, or text recognized in a PDF or photo.
    pub text: Secret,
    /// Keep the codes already saved and add the new ones.
    #[serde(default)]
    pub append: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: ItemId,
    pub count: usize,
    pub remaining: usize,
}

#[action(
    id = "item.recovery-codes-set",
    summary = "Save a site's 2FA recovery codes from pasted or recognized text",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let mut item = state
        .item(&input.id)
        .cloned()
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    let spec = layout::spec(&item)?;
    if spec.field("recovery-codes").is_none() {
        return Err(OpError::UnknownField {
            item_type: spec.id.into(),
            field: "recovery-codes".into(),
        });
    }
    let parsed = RecoveryCodes::parse(input.text.expose());
    if parsed.is_empty() {
        return Err(OpError::Invalid("no recovery codes found in the text".into()));
    }
    let mut codes = RecoveryCodes::from_value(structured::text(&item, "recovery-codes"));
    if input.append {
        codes.append(parsed);
    } else {
        codes.replace(parsed);
    }
    let output = Output {
        id: input.id,
        count: codes.0.len(),
        remaining: codes.remaining(),
    };
    let effects = if structured::set(&mut item, "recovery-codes", codes.to_value()) {
        item.updated_ms = env.now_ms;
        vec![Effect::PutItem(Box::new(item))]
    } else {
        Vec::new()
    };
    Ok(Change { effects, output })
}
