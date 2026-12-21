use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::universal_memory as memory;
use crate::autofill::rule;
use crate::model::{Effect, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub app: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub forgot: bool,
}

#[action(
    id = "autofill.universal-forget",
    summary = "Forget the items and fill method remembered for an app",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let app = memory::app(&input.app)?;
    let mut settings = rule::settings(state, env.now_ms);
    if !memory::remove(&mut settings, &app) {
        return Ok(Change {
            effects: Vec::new(),
            output: Output { forgot: false },
        });
    }
    settings.updated_ms = env.now_ms;
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(settings))],
        output: Output { forgot: true },
    })
}
