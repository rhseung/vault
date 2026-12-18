use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::structured;
use crate::model::{Effect, ItemId, Secret, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
    pub text: Secret,
    // 비우면 아이템의 환경 프로필, 그것도 없으면 default.
    pub profile: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: ItemId,
    pub profile: String,
    pub added: Vec<String>,
    pub changed: Vec<String>,
}

#[action(
    id = "item.env-paste",
    summary = "Paste a .env file into an environment variable bundle",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let mut item = state
        .item(&input.id)
        .cloned()
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    let mut table = structured::env_table(&item)?;
    let profile = structured::profile(&item, input.profile.as_deref());
    let pasted = table
        .paste(input.text.expose(), &profile)
        .map_err(|e| OpError::Invalid(e.to_string()))?;
    let mut effects = Vec::new();
    if !pasted.added.is_empty() || !pasted.changed.is_empty() {
        structured::set(&mut item, "variables", table.to_value());
        item.updated_ms = env.now_ms;
        effects.push(Effect::PutItem(Box::new(item)));
    }
    Ok(Change {
        effects,
        output: Output {
            id: input.id,
            profile,
            added: pasted.added,
            changed: pasted.changed,
        },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::{apply, bundle};
    use crate::model::State;
    use crate::registry::{Caller, Env};

    #[test]
    fn pastes_and_hides_secret_rows() {
        let mut state = State::default();
        let id = bundle(&mut state);
        let pasted = apply(
            &mut state,
            &super::SPEC,
            json!({ "id": id, "text": "PORT=3000\nSTRIPE_SECRET_KEY=sk_test_abc\n" }),
        );
        assert_eq!(
            pasted.map(|o| o["added"].clone()),
            Some(json!(["PORT", "STRIPE_SECRET_KEY"]))
        );
        let shown = crate::items::get::SPEC
            .run(&state, json!({ "id": id }), &Env::fixed(Caller::Human))
            .map_or_default(|o| o.output.to_string());
        assert!(shown.contains("PORT=3000"));
        assert!(shown.contains("STRIPE_SECRET_KEY"));
        assert!(!shown.contains("sk_test_abc"));
        let found = crate::items::list::SPEC
            .run(&state, json!({ "query": "sk_test" }), &Env::fixed(Caller::Human))
            .map_or_default(|o| o.output["items"].clone());
        assert_eq!(found, json!([]));
    }

    #[test]
    fn bad_lines_name_the_line() {
        let mut state = State::default();
        let id = bundle(&mut state);
        let outcome = super::SPEC.run(
            &state,
            json!({ "id": id, "text": "A=1\nnot a pair\n" }),
            &Env::fixed(Caller::Human),
        );
        assert!(outcome.is_err_and(|e| e.to_string().starts_with("line 2")));
    }
}
