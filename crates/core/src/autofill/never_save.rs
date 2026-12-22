use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::rule;
use crate::model::{Effect, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub host: String,
    #[serde(default = "yes")]
    pub never: bool,
}

const fn yes() -> bool {
    true
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub host: String,
    pub never: bool,
}

#[action(
    id = "autofill.never-save",
    summary = "Stop or resume offering to save logins on a site",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let host = rule::host(&input.host)?;
    let mut settings = rule::settings(state, env.now_ms);
    rule::set_never_save(&mut settings, &host, input.never);
    settings.updated_ms = env.now_ms;
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(settings))],
        output: Output {
            host,
            never: input.never,
        },
    })
}
