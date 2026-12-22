use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};

use crate::import::draft::Draft;
use crate::items::cxf;
use crate::model::{ItemId, State};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedItem {
    pub title: String,
    pub reason: String,
}

// CXF 계정(CXP로 받은 것이나 CXF 파일의 accounts)의 항목을 가져오기 초안으로 바꾼다.
// 모음(collection)은 태그가 된다. Vault에는 폴더가 없다.
pub fn drafts(accounts: &[Value]) -> (Vec<Draft>, Vec<SkippedItem>) {
    let mut out = Vec::new();
    let mut skipped = Vec::new();
    for account in accounts {
        let collections = collection_tags(account);
        for item in array(account.get("items")) {
            let title = item
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            match cxf::import(item, ItemId(String::new()), 0) {
                Ok(imported) => {
                    let mut draft = Draft::from_item(&imported.item);
                    for leftover in imported.leftovers {
                        draft.add(&leftover.label, leftover.value.expose(), true);
                    }
                    draft.urls.extend(imported.urls);
                    draft.tags = strings(item.get("tags"));
                    if let Some(tags) = item
                        .get("id")
                        .and_then(Value::as_str)
                        .and_then(|id| collections.get(id))
                    {
                        draft.tags.extend(tags.iter().cloned());
                    }
                    draft.modified_ms = item.get("modifiedAt").and_then(Value::as_u64).map(|s| s * 1000);
                    out.push(draft);
                }
                Err(error) => skipped.push(SkippedItem {
                    title,
                    reason: error.to_string(),
                }),
            }
        }
    }
    (out, skipped)
}

// CXP로 내보낼 CXF 계정 하나. 값이 평문으로 들어 있으니 시스템 내보내기 API에만 넘긴다.
pub fn account(state: &State, account_id: &str, user_name: &str, email: &str) -> (Value, Vec<SkippedItem>) {
    let mut items = Vec::new();
    let mut skipped = Vec::new();
    for item in state.items().filter(|item| item.trashed_ms.is_none()) {
        match cxf::export(item) {
            Ok(mut value) => {
                if !item.tags.is_empty() {
                    value["tags"] = json!(item.tags);
                }
                items.push(value);
            }
            Err(error) => skipped.push(SkippedItem {
                title: item.title.clone(),
                reason: error.to_string(),
            }),
        }
    }
    let value = json!({
        "id": URL_SAFE_NO_PAD.encode(account_id.as_bytes()),
        "username": user_name,
        "email": email,
        "collections": [],
        "items": items,
    });
    (value, skipped)
}

fn collection_tags(account: &Value) -> BTreeMap<String, Vec<String>> {
    let mut tags: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut stack: Vec<(&Value, Vec<String>)> = array(account.get("collections"))
        .map(|c| (c, Vec::new()))
        .collect();
    while let Some((collection, parents)) = stack.pop() {
        let mut path = parents;
        if let Some(title) = collection.get("title").and_then(Value::as_str) {
            path.push(title.to_owned());
        }
        for linked in array(collection.get("items")) {
            if let Some(id) = linked.get("item").and_then(Value::as_str) {
                tags.entry(id.to_owned()).or_default().push(path.join("/"));
            }
        }
        for sub in array(collection.get("subcollections")) {
            stack.push((sub, path.clone()));
        }
    }
    tags
}

fn array(value: Option<&Value>) -> impl Iterator<Item = &Value> {
    value.and_then(Value::as_array).into_iter().flatten()
}

fn strings(value: Option<&Value>) -> Vec<String> {
    array(value)
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{account, drafts};
    use crate::items::test_support::login;

    #[test]
    fn collections_become_tags_and_exported_items_come_back() {
        let accounts = [json!({
            "id": "a", "username": "", "email": "me@example.test",
            "collections": [{ "id": "c", "title": "Work", "items": [{ "item": "i1", "account": "a" }],
                "subcollections": [{ "id": "d", "title": "Infra", "items": [{ "item": "i1" }] }] }],
            "items": [
                { "id": "i1", "title": "GitHub", "credentials": [{ "type": "basic-auth",
                    "username": { "fieldType": "string", "value": "octo" },
                    "password": { "fieldType": "concealed-string", "value": "pw" } }] },
                { "id": "i2", "title": "Broken" }
            ]
        })];
        let (items, skipped) = drafts(&accounts);
        assert_eq!(items.len(), 1);
        assert_eq!(skipped.len(), 1);
        let mut tags = items[0].tags.clone();
        tags.sort();
        assert_eq!(tags, ["Work", "Work/Infra"]);

        let (state, _) = login();
        let (exported, skipped) = account(&state, "acct", "me", "me@example.test");
        assert_eq!(skipped, []);
        let (back, _) = drafts(&[exported]);
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].title, "GitHub");
    }
}
