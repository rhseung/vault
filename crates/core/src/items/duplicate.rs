use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::layout;
use crate::model::{Effect, Item, ItemId, State};
use crate::registry::{Change, Env, FieldKind, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
    // 비우면 원래 제목을 쓴다.
    pub title: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: ItemId,
}

// 지금 보이는 필드와 섹션만 옮기고 기록과 시각은 새로 시작한다.
// 패스키는 사이트에 등록된 자격 증명 하나라 옮기지 않는다.
#[action(
    id = "item.duplicate",
    summary = "Copy an item into a new one",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let source = state
        .item(&input.id)
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    let id = ItemId(env.fresh_id());
    let title = input.title.unwrap_or_else(|| source.title.clone());
    let spec = layout::spec(source)?;
    let passkeys: Vec<&str> = layout::ordered(source, spec)
        .into_iter()
        .filter(|f| f.kind == FieldKind::Passkey)
        .map(|f| f.id)
        .collect();
    let mut copy = Item::new(id.clone(), &source.item_type, title, env.now_ms);
    copy.fields = source
        .fields
        .iter()
        .filter(|(id, _)| !passkeys.contains(&id.as_str()))
        .map(|(id, f)| (id.clone(), f.clone()))
        .collect();
    copy.sections.clone_from(&source.sections);
    copy.tags.clone_from(&source.tags);
    copy.color.clone_from(&source.color);
    copy.unknown.clone_from(&source.unknown);
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(copy))],
        output: Output { id },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::{apply, login};
    use crate::model::ItemId;

    #[test]
    fn copies_fields_under_a_new_id() {
        let (mut state, id) = login();
        let out = apply(
            &mut state,
            &super::SPEC,
            json!({ "id": id, "title": "GitHub copy" }),
        );
        let copy = out.map_or_default(|o| o["id"].as_str().unwrap_or_default().to_owned());
        assert_ne!(copy, id.0);
        let item = state.item(&ItemId(copy));
        assert_eq!(item.map(|i| i.title.as_str()), Some("GitHub copy"));
        assert_eq!(
            item.and_then(|i| i.fields.get("password"))
                .map(|f| f.value.expose().to_owned()),
            Some("hunter2".to_owned())
        );
        assert!(item.is_some_and(|i| i.history.is_empty()));
    }
}
