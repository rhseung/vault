use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::rule::{self, SiteRule};
use crate::model::State;
use crate::registry::{Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub host: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub rules: Vec<SiteRule>,
    pub never_save: Vec<String>,
}

#[query(
    id = "autofill.rules",
    summary = "List learned boxes, optionally for one site",
    access = "read"
)]
pub fn run(state: &State, input: Input, _env: &Env) -> Result<Output, OpError> {
    let host = input.host.as_deref().map(rule::host).transpose()?;
    let mut rules: Vec<SiteRule> = rule::all(state)
        .into_iter()
        .filter(|r| host.as_ref().is_none_or(|h| *h == r.host))
        .collect();
    rules.sort_by(|a, b| (&a.host, &a.signature).cmp(&(&b.host, &b.signature)));
    let mut never_save = rule::never_save(state);
    never_save.sort();
    Ok(Output { rules, never_save })
}
