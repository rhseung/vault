use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::layout;
use crate::model::{ItemId, Secret, State};
use crate::registry::{ApprovalRequest, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
    // 비우면 숨김 필드 전부.
    pub field: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: ItemId,
    pub values: BTreeMap<String, Secret>,
}

#[query(
    id = "item.reveal",
    summary = "Show an item's concealed values",
    access = "reveal"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Output, OpError> {
    let item = state
        .item(&input.id)
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    let spec = layout::spec(item)?;
    let fields = layout::ordered(item, spec);
    if let Some(wanted) = &input.field
        && !fields.iter().any(|f| f.id == wanted)
    {
        return Err(OpError::UnknownField {
            item_type: spec.id.into(),
            field: wanted.clone(),
        });
    }
    // "볼 때 다시 확인"을 켠 칸은 이번 요청이 확인을 거쳤을 때만 낸다. 전부 달라고 하면 그 칸만 빼고 준다.
    if let Some(wanted) = &input.field
        && !env.approved
        && fields.iter().any(|f| f.id == wanted && f.field.reauth)
    {
        return Err(OpError::NeedsApproval(ApprovalRequest {
            op: "item.reveal".into(),
            caller: env.caller.clone(),
        }));
    }
    let values = fields
        .into_iter()
        .filter(|f| match &input.field {
            Some(wanted) => f.id == wanted,
            None => f.concealed && (env.approved || !f.field.reauth),
        })
        .map(|f| (f.id.to_owned(), f.field.value.clone()))
        .collect();
    Ok(Output { id: input.id, values })
}

// "볼 때 다시 확인"을 켠 칸의 값을 내는 다른 op(QR, 일회용 코드, 필드 기록)도 같은 확인을 거친다.
pub(crate) fn require_approval(
    item: &crate::model::Item,
    field: &str,
    op: &str,
    env: &Env,
) -> Result<(), OpError> {
    if !env.approved && item.fields.get(field).is_some_and(|f| f.reauth) {
        return Err(OpError::NeedsApproval(ApprovalRequest {
            op: op.into(),
            caller: env.caller.clone(),
        }));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::apply;
    use crate::model::State;
    use crate::registry::{Caller, Env, OpError};

    #[test]
    fn fields_marked_for_reauth_need_a_fresh_confirmation() {
        let mut state = State::default();
        let made = apply(
            &mut state,
            &crate::items::create::SPEC,
            json!({ "type": "login", "title": "Bank", "fields": { "username": "me", "password": "not-real" } }),
        );
        let id = made.map_or_default(|o| o["id"].clone());
        apply(
            &mut state,
            &crate::items::edit_field::SPEC,
            json!({ "item": id, "field": "password", "reauth": true }),
        );
        let env = Env::fixed(Caller::Human);
        let one = super::SPEC.run(&state, json!({ "id": id, "field": "password" }), &env);
        assert!(matches!(one, Err(OpError::NeedsApproval(_))));
        let all = super::SPEC.run(&state, json!({ "id": id }), &env);
        assert!(all.is_ok_and(|o| o.output["values"].get("password").is_none()));
        let approved = Env {
            approved: true,
            ..Env::fixed(Caller::Human)
        };
        let one = super::SPEC.run(&state, json!({ "id": id, "field": "password" }), &approved);
        assert!(one.is_ok_and(|o| o.output["values"]["password"] == "not-real"));
    }
}
