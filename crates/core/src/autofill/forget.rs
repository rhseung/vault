use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::rule;
use crate::model::{Effect, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub host: String,
    // 없으면 그 사이트의 규칙을 모두 지운다.
    pub signature: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub removed: usize,
}

#[action(
    id = "autofill.forget",
    summary = "Forget learned boxes on a site",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let host = rule::host(&input.host)?;
    let signature = input.signature.as_deref().map(rule::signature).transpose()?;
    let Some(mut settings) = state.settings().cloned() else {
        return Ok(Change {
            effects: Vec::new(),
            output: Output { removed: 0 },
        });
    };
    let removed = rule::remove(&mut settings, &host, signature.as_deref());
    if removed == 0 {
        return Ok(Change {
            effects: Vec::new(),
            output: Output { removed },
        });
    }
    settings.updated_ms = env.now_ms;
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(settings))],
        output: Output { removed },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::autofill::rule;
    use crate::items::test_support::apply;
    use crate::model::State;

    fn learn(state: &mut State, host: &str, signature: &str) {
        apply(
            state,
            &crate::autofill::ignore::SPEC,
            json!({ "host": host, "signature": signature }),
        );
    }

    #[test]
    fn forgets_one_box_or_the_whole_site() {
        let mut state = State::default();
        learn(&mut state, "a.example", "id:one");
        learn(&mut state, "a.example", "id:two");
        learn(&mut state, "b.example", "id:one");
        let one = apply(
            &mut state,
            &super::SPEC,
            json!({ "host": "a.example", "signature": "id:one" }),
        );
        assert_eq!(one.map(|o| o["removed"].clone()), Some(json!(1)));
        let site = apply(&mut state, &super::SPEC, json!({ "host": "A.example" }));
        assert_eq!(site.map(|o| o["removed"].clone()), Some(json!(1)));
        let rules = rule::all(&state);
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].host, "b.example");
    }
}
