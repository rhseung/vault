use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;
use zeroize::Zeroizing;

use crate::model::{Effect, Item, ItemId, Secret, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    // item.export가 준 값.
    pub item: Secret,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: ItemId,
}

// 금고를 옮겨도 ID와 필드 기록을 그대로 둔다. 이 금고에 같은 ID가 이미 있으면 덮어쓰지 않는다.
#[action(
    id = "item.adopt",
    summary = "Take in an item moved from another vault",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let bytes = Zeroizing::new(STANDARD.decode(input.item.expose()).map_err(|_| OpError::Input)?);
    let mut item = Item::from_cbor(&bytes).map_err(|_| OpError::Input)?;
    if item.is_settings() || state.record(&item.id).is_some() {
        return Err(OpError::Input);
    }
    item.updated_ms = env.now_ms;
    let id = item.id.clone();
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(item))],
        output: Output { id },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::{apply, login};
    use crate::model::State;
    use crate::registry::{Caller, Env};

    #[test]
    fn moves_an_item_with_its_id_and_values() {
        let (source, id) = login();
        let exported = crate::items::export::SPEC
            .run(&source, json!({ "id": id }), &Env::fixed(Caller::Human))
            .map_or_else(|_| serde_json::Value::Null, |o| o.output);
        let mut target = State::named("team");
        assert!(apply(&mut target, &super::SPEC, json!({ "item": exported["item"] })).is_some());
        let moved = target.item(&id);
        assert_eq!(moved.map(|i| i.title.as_str()), Some("GitHub"));
        assert_eq!(
            moved
                .and_then(|i| i.fields.get("password"))
                .map(|f| f.value.expose().to_owned()),
            Some("hunter2".to_owned())
        );
        assert!(apply(&mut target, &super::SPEC, json!({ "item": exported["item"] })).is_none());
    }
}
