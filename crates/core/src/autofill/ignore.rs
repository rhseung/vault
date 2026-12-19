use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::rule::{self, SiteRule, Target};
use crate::model::{Effect, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub host: String,
    pub signature: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub rule: SiteRule,
}

#[action(
    id = "autofill.ignore",
    summary = "Never fill a box on a site",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let rule = SiteRule {
        host: rule::host(&input.host)?,
        signature: rule::signature(&input.signature)?,
        target: Target::Never,
    };
    let mut settings = rule::settings(state, env.now_ms);
    rule::put(&mut settings, &rule)?;
    settings.updated_ms = env.now_ms;
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(settings))],
        output: Output { rule },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::autofill::rule::{self, Target};
    use crate::items::test_support::apply;
    use crate::model::State;

    #[test]
    fn replaces_a_learned_rule() {
        let mut state = State::default();
        apply(
            &mut state,
            &crate::autofill::learn::SPEC,
            json!({ "host": "a.example", "signature": "id:no", "fill": "kind", "kind": "student-id" }),
        );
        apply(
            &mut state,
            &super::SPEC,
            json!({ "host": "a.example", "signature": "id:no" }),
        );
        let rules = rule::all(&state);
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].target, Target::Never);
    }
}
