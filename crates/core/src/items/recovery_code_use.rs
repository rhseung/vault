use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::structured;
use crate::model::{Effect, ItemId, RecoveryCodes, Secret, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
    pub code: Secret,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: ItemId,
    pub remaining: usize,
}

#[action(
    id = "item.recovery-code-use",
    summary = "Mark a 2FA recovery code as used",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let mut item = state
        .item(&input.id)
        .cloned()
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    let mut codes = RecoveryCodes::from_value(structured::text(&item, "recovery-codes"));
    if !codes.mark_used(input.code.expose()) {
        return Err(OpError::Invalid(
            "that code is not one of this item's recovery codes".into(),
        ));
    }
    let remaining = codes.remaining();
    let effects = if structured::set(&mut item, "recovery-codes", codes.to_value()) {
        item.updated_ms = env.now_ms;
        vec![Effect::PutItem(Box::new(item))]
    } else {
        Vec::new()
    };
    Ok(Change {
        effects,
        output: Output {
            id: input.id,
            remaining,
        },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::{apply, login};
    use crate::registry::{Caller, Env};

    const URI: &str = "otpauth://totp/GitHub:octo?secret=JBSWY3DPEHPK3PXP&issuer=GitHub";

    #[test]
    fn two_factor_section_from_qr_and_pasted_codes() {
        let (mut state, id) = login();
        apply(
            &mut state,
            &crate::items::edit::SPEC,
            json!({ "id": id, "fields": { "website": "https://github.com" } }),
        );

        let matched = crate::items::otp_match::SPEC
            .run(
                &state,
                json!({ "uri": URI, "website": "https://github.com/settings/security" }),
                &Env::fixed(Caller::Human),
            )
            .map_or_default(|o| o.output);
        assert_eq!(matched["candidates"][0]["id"], json!(id.0));
        assert_eq!(matched["issuer"], json!("GitHub"));

        let set = apply(
            &mut state,
            &crate::items::otp_set::SPEC,
            json!({ "id": id, "uri": URI }),
        );
        assert_eq!(set.map(|o| o["created"].clone()), Some(json!(false)));
        let code = crate::items::otp_code::SPEC
            .run(&state, json!({ "id": id }), &Env::fixed(Caller::Human))
            .map_or_default(|o| o.output);
        assert_eq!(code["code"].as_str().map(str::len), Some(6));

        let fresh = apply(
            &mut state,
            &crate::items::otp_set::SPEC,
            json!({ "uri": "otpauth://totp/Acme:me?secret=JBSWY3DPEHPK3PXP&issuer=Acme" }),
        );
        assert_eq!(fresh.map(|o| o["created"].clone()), Some(json!(true)));
        assert!(state.items().any(|i| i.title == "Acme"));

        let saved = apply(
            &mut state,
            &crate::items::recovery_codes_set::SPEC,
            json!({ "id": id, "text": "Your codes:\n1. 1234 5678\n2. 2345 6789\n3. 3456 7890" }),
        );
        assert_eq!(saved.map(|o| o["count"].clone()), Some(json!(3)));
        let used = apply(&mut state, &super::SPEC, json!({ "id": id, "code": "12345678" }));
        assert_eq!(used.map(|o| o["remaining"].clone()), Some(json!(2)));
        let wrong = crate::items::recovery_code_use::SPEC.run(
            &state,
            json!({ "id": id, "code": "0000" }),
            &Env::fixed(Caller::Human),
        );
        assert!(wrong.is_err());
    }
}
