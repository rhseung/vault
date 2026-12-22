use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use crate::model::{Effect, ItemId, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
    pub field: String,
    /// `at_ms`, `counter` and `device` of the entry from `item.history`.
    pub at_ms: u64,
    pub counter: u32,
    pub device: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: ItemId,
}

// 되돌리기도 평범한 수정이라 지금 값은 기록에 남는다.
#[action(
    id = "item.history-restore",
    summary = "Put an earlier value of a field back",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let mut item = state
        .item(&input.id)
        .cloned()
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    let value = item
        .history
        .iter()
        .find(|r| {
            r.field == input.field
                && r.at.ms == input.at_ms
                && r.at.counter == input.counter
                && r.at.device == input.device
        })
        .map(|r| r.value.clone())
        .ok_or(OpError::Input)?;
    let field = item
        .fields
        .get_mut(&input.field)
        .ok_or_else(|| OpError::UnknownField {
            item_type: item.item_type.clone(),
            field: input.field.clone(),
        })?;
    field.value = value;
    item.updated_ms = env.now_ms;
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(item))],
        output: Output { id: input.id },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::model::{Hlc, State};
    use crate::registry::{Caller, Env, OpSpec};

    fn run(state: &mut State, op: &OpSpec, input: Value, tick: u64) -> Option<Value> {
        let env = Env {
            hlc: Hlc::new(tick, 0, "mac"),
            seed: [u8::try_from(tick).unwrap_or(0); 16],
            ..Env::fixed(Caller::Human)
        };
        let outcome = op.run(state, input, &env).ok()?;
        for effect in &outcome.effects {
            state.apply(effect);
        }
        Some(outcome.output)
    }

    #[test]
    fn keeps_earlier_passwords_and_puts_one_back() {
        let mut state = State::default();
        let created = run(
            &mut state,
            &crate::items::create::SPEC,
            json!({ "type": "login", "title": "GitHub", "fields": { "username": "octo", "password": "fake-one" } }),
            1,
        );
        let id = created.map_or_default(|o| o["id"].clone());
        for (tick, password) in [(2, "fake-two"), (3, "fake-three")] {
            run(
                &mut state,
                &crate::items::edit::SPEC,
                json!({ "id": id, "fields": { "password": password, "username": format!("user{tick}") } }),
                tick,
            );
        }
        let history = run(
            &mut state,
            &crate::items::history::SPEC,
            json!({ "id": id, "field": "password" }),
            4,
        );
        let entries = history.map_or_default(|o| o["entries"].clone());
        let values: Vec<&str> = entries
            .as_array()
            .map_or_default(|a| a.iter().filter_map(|e| e["value"].as_str()).collect());
        assert_eq!(values, ["fake-two", "fake-one"]);
        let usernames = run(
            &mut state,
            &crate::items::history::SPEC,
            json!({ "id": id, "field": "username" }),
            4,
        );
        assert_eq!(usernames.map_or_default(|o| o["entries"].clone()), json!([]));

        let oldest = &entries[1];
        let restored = run(
            &mut state,
            &super::SPEC,
            json!({ "id": id, "field": "password", "at_ms": oldest["at_ms"], "counter": oldest["counter"], "device": oldest["device"] }),
            5,
        );
        assert!(restored.is_some());
        let after = run(
            &mut state,
            &crate::items::reveal::SPEC,
            json!({ "id": id, "field": "password" }),
            6,
        );
        assert_eq!(
            after.map_or_default(|o| o["values"]["password"].clone()),
            json!("fake-one")
        );
        let history = run(
            &mut state,
            &crate::items::history::SPEC,
            json!({ "id": id, "field": "password" }),
            6,
        );
        let values = history.map_or_default(|o| o["entries"].clone());
        assert_eq!(values.as_array().map(Vec::len), Some(2));
    }
}
