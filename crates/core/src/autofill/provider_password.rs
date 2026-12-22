use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use crate::items::structured::text;
use crate::model::{ItemId, Secret, State};
use crate::registry::{Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub item: ItemId,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub user: String,
    pub password: Secret,
}

#[query(
    id = "autofill.provider-password",
    summary = "Give the system autofill a login's user name and password",
    access = "reveal"
)]
pub fn run(state: &State, input: Input, _env: &Env) -> Result<Output, OpError> {
    let item = state
        .item(&input.item)
        .filter(|i| i.trashed_ms.is_none() && i.item_type == "login")
        .ok_or_else(|| OpError::NotFound(input.item.clone()))?;
    let password = text(item, "password");
    if password.is_empty() {
        return Err(OpError::Invalid(format!("{} has no password", item.title)));
    }
    Ok(Output {
        user: text(item, "username").to_owned(),
        password: Secret::new(password),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::apply;
    use crate::model::State;
    use crate::registry::{Caller, Env};

    #[test]
    fn lists_identities_without_secrets_and_hands_out_the_password() {
        let mut state = State::default();
        let fields = json!({
            "username": "octo",
            "password": "fake-password",
            "website": "https://www.github.com/login",
            "otp": "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP",
        });
        let created = apply(
            &mut state,
            &crate::items::create::SPEC,
            json!({ "type": "login", "title": "GitHub", "fields": fields }),
        )
        .unwrap_or_default();
        let id = created["id"].as_str().unwrap_or_default().to_owned();
        let env = Env::fixed(Caller::Human);
        let listed = crate::autofill::provider_identities::SPEC
            .run(&state, json!({}), &env)
            .map_or_else(|_| serde_json::Value::Null, |o| o.output);
        assert_eq!(listed["passwords"][0]["service"], "github.com");
        assert_eq!(listed["passwords"][0]["user"], "octo");
        assert_eq!(listed["codes"][0]["label"], "octo");
        assert!(!listed.to_string().contains("fake-password"));
        let out = super::SPEC
            .run(&state, json!({ "item": id }), &env)
            .map_or_else(|_| serde_json::Value::Null, |o| o.output);
        assert_eq!(out["password"], "fake-password");

        apply(
            &mut state,
            &crate::items::add_field::SPEC,
            json!({ "item": id, "kind": "url", "label": "웹사이트", "value": "https://gist.github.io" }),
        );
        let listed = crate::autofill::provider_identities::SPEC
            .run(&state, json!({}), &env)
            .map_or_else(|_| serde_json::Value::Null, |o| o.output);
        let services: Vec<&str> = listed["passwords"]
            .as_array()
            .map_or_default(|a| a.iter().filter_map(|p| p["service"].as_str()).collect());
        assert_eq!(services, ["gist.github.io", "github.com"]);
    }
}
