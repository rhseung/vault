use schemars::JsonSchema;
use serde::Deserialize;
use vault_macros::action;

use super::preferences::Output;
use super::rule;
use crate::model::{Effect, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub autosubmit: Option<bool>,
}

#[action(
    id = "autofill.set-preferences",
    summary = "Change the autofill settings shared by every device",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let mut settings = rule::settings(state, env.now_ms);
    if let Some(on) = input.autosubmit {
        rule::set_preference(&mut settings, "autosubmit", if on { "on" } else { "off" });
    }
    settings.updated_ms = env.now_ms;
    let autosubmit = rule::autosubmit(state);
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(settings))],
        output: Output {
            autosubmit: input.autosubmit.unwrap_or(autosubmit),
        },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::apply;
    use crate::model::State;
    use crate::registry::{Caller, Env};

    #[test]
    fn websites_can_override_the_default() {
        let mut state = State::default();
        let made = apply(
            &mut state,
            &crate::autofill::save_login::SPEC,
            json!({ "url": "https://login.example.com", "username": "octo", "password": "not-real-1" }),
        );
        let id = made.map_or_default(|o| o["item"].clone());
        let submit = |state: &State| {
            crate::autofill::site_fill::SPEC
                .run(
                    state,
                    json!({ "url": "https://login.example.com/in", "item": id }),
                    &Env {
                        approved: true,
                        ..Env::fixed(Caller::Human)
                    },
                )
                .ok()
                .map(|o| o.output.get("submit").is_some())
        };
        assert_eq!(submit(&state), Some(true));
        apply(&mut state, &super::SPEC, json!({ "autosubmit": false }));
        assert_eq!(submit(&state), Some(false));
        apply(
            &mut state,
            &crate::items::edit_field::SPEC,
            json!({ "item": id, "field": "website", "autosubmit": "always" }),
        );
        assert_eq!(submit(&state), Some(true));
        apply(
            &mut state,
            &crate::items::edit_field::SPEC,
            json!({ "item": id, "field": "website", "autosubmit": "" }),
        );
        assert_eq!(submit(&state), Some(false));
    }
}
