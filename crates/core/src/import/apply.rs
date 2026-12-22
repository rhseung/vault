use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::draft::{self, Draft};
use crate::model::{Effect, Item, ItemId, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum OnDuplicate {
    // 빈 필드를 채우고, 다른 값은 필드 기록에 남긴다.
    #[default]
    Merge,
    Skip,
    Keep,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub items: Vec<Draft>,
    #[serde(default)]
    pub duplicates: OnDuplicate,
    // 항목 번호별로 다르게 고른 것.
    #[serde(default)]
    pub decisions: BTreeMap<usize, OnDuplicate>,
}

#[derive(Debug, Default, Serialize, JsonSchema)]
pub struct Output {
    pub created: Vec<ItemId>,
    pub merged: Vec<ItemId>,
    pub unchanged: usize,
    pub skipped: usize,
    pub failed: Vec<Failed>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Failed {
    pub index: usize,
    pub title: String,
    pub reason: String,
}

#[action(
    id = "import.apply",
    summary = "Import items, merging or skipping duplicates",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let mut out = Output::default();
    let mut index_by_key: BTreeMap<String, ItemId> = super::preview::existing_keys(state)
        .into_iter()
        .map(|(key, (id, _))| (key, id))
        .collect();
    let mut touched: BTreeMap<ItemId, Item> = BTreeMap::new();
    let mut order: Vec<ItemId> = Vec::new();
    let mut counter = 0u64;
    let mut next_id = || {
        counter += 1;
        env.derived_id(counter)
    };
    for (index, draft) in input.items.iter().enumerate() {
        let id = ItemId(next_id());
        let item = match draft::to_item(draft, id.clone(), env, &mut next_id) {
            Ok(item) => item,
            Err(error) => {
                out.failed.push(Failed {
                    index,
                    title: draft.title.clone(),
                    reason: error.to_string(),
                });
                continue;
            }
        };
        let key = draft::duplicate_key(&item);
        let decision = input.decisions.get(&index).copied().unwrap_or(input.duplicates);
        let found = index_by_key
            .get(&key)
            .or_else(|| draft::attach_key(&item).and_then(|k| index_by_key.get(&k)))
            .cloned();
        match (found, decision) {
            (Some(_), OnDuplicate::Skip) => out.skipped += 1,
            (Some(existing_id), OnDuplicate::Merge) => {
                let existing = touched
                    .remove(&existing_id)
                    .or_else(|| state.item(&existing_id).cloned());
                let Some(mut existing) = existing else {
                    continue;
                };
                if draft::merge_into(&mut existing, &item, env, &mut next_id) {
                    if !out.merged.contains(&existing_id) && !out.created.contains(&existing_id) {
                        out.merged.push(existing_id.clone());
                    }
                    if !order.contains(&existing_id) {
                        order.push(existing_id.clone());
                    }
                } else {
                    out.unchanged += 1;
                }
                touched.insert(existing_id, existing);
            }
            (_, _) => {
                index_by_key.entry(key).or_insert_with(|| id.clone());
                out.created.push(id.clone());
                order.push(id.clone());
                touched.insert(id, item);
            }
        }
    }
    let effects = order
        .into_iter()
        .filter_map(|id| touched.remove(&id))
        .map(|item| Effect::PutItem(Box::new(item)))
        .collect();
    Ok(Change { effects, output: out })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::items::test_support::{apply, login};
    use crate::model::State;
    use crate::registry::{Caller, Env};

    fn drafts() -> Value {
        json!([
            { "type": "login", "title": "GitHub", "fields": { "username": "Octo", "password": "new-pw" },
              "urls": ["https://www.github.com/login", "https://gist.github.com"], "tags": ["dev"] },
            { "type": "login", "title": "Shop", "fields": { "username": "me", "password": "pw" }, "urls": ["https://shop.test"],
              "custom": [{ "label": "PIN", "value": "1234", "concealed": true, "section": "Extra" }],
              "sourceType": "Login" },
            { "type": "secure-note", "title": "Membership", "fields": { "notes": "no 42" }, "source_type": "Membership" },
            { "type": "nope", "title": "Broken" }
        ])
    }

    #[test]
    fn preview_counts_and_finds_duplicates_without_values() {
        let (mut state, id) = login();
        apply(
            &mut state,
            &crate::items::edit::SPEC,
            json!({ "id": id, "fields": { "website": "github.com" } }),
        );
        let preview = super::super::preview::SPEC
            .run(&state, json!({ "items": drafts() }), &Env::fixed(Caller::Human))
            .map(|o| o.output);
        let text = preview.as_ref().map_or_default(ToString::to_string);
        assert!(!text.contains("new-pw") && !text.contains("1234"));
        let preview = preview.unwrap_or_default();
        assert_eq!(preview["total"], 4);
        assert_eq!(preview["by_type"], json!({ "login": 2, "secure-note": 1 }));
        assert_eq!(preview["duplicates"][0]["index"], 0);
        assert_eq!(
            preview["converted"],
            json!([{ "from": "Membership", "to": "secure-note", "count": 1 }])
        );
        assert_eq!(preview["unsupported"][0]["title"], "Broken");
        assert_eq!(preview["custom_fields"], 2);
    }

    #[test]
    fn merges_keeps_and_skips() {
        let (mut state, id) = login();
        apply(
            &mut state,
            &crate::items::edit::SPEC,
            json!({ "id": id, "fields": { "website": "https://github.com" } }),
        );
        let merged = apply(&mut state, &super::SPEC, json!({ "items": drafts() })).unwrap_or_default();
        assert_eq!(merged["merged"], json!([id.0]));
        assert_eq!(merged["created"].as_array().map(Vec::len), Some(2));
        assert_eq!(merged["failed"][0]["title"], "Broken");
        let github = state.item(&id).cloned().unwrap_or_else(|| unreachable!());
        assert_eq!(github.fields["password"].value.expose(), "hunter2");
        assert!(
            github
                .history
                .iter()
                .any(|r| r.field == "password" && r.value.expose() == "new-pw")
        );
        assert_eq!(github.tags, ["dev"]);
        assert!(
            github
                .fields
                .values()
                .any(|f| f.value.expose() == "https://gist.github.com")
        );

        let again = apply(&mut state, &super::SPEC, json!({ "items": drafts() })).unwrap_or_default();
        assert_eq!(again["merged"], json!([]));
        assert_eq!(again["unchanged"], 3);
        let count = state.items().count();
        let skipped = apply(
            &mut state,
            &super::SPEC,
            json!({ "items": drafts(), "duplicates": "skip" }),
        )
        .unwrap_or_default();
        assert_eq!(skipped["skipped"], 3);
        let kept = apply(
            &mut state,
            &super::SPEC,
            json!({ "items": drafts(), "decisions": { "0": "keep" }, "duplicates": "skip" }),
        )
        .unwrap_or_default();
        assert_eq!(kept["created"].as_array().map(Vec::len), Some(1));
        assert_eq!(state.items().count(), count + 1);
        assert!(State::default().items().next().is_none());
    }

    #[test]
    fn codes_from_an_authenticator_join_the_matching_login() {
        let (mut state, id) = login();
        apply(
            &mut state,
            &crate::items::edit::SPEC,
            json!({ "id": id, "fields": { "website": "https://github.com/login" } }),
        );
        let otp = "otpauth://totp/GitHub:octo?secret=JBSWY3DPEHPK3PXP&issuer=GitHub";
        let codes = json!([
            { "type": "login", "title": "GitHub", "fields": { "username": "Octo", "otp": otp } },
            { "type": "login", "title": "Slack", "fields": { "username": "me", "otp": otp } },
        ]);
        let preview = apply(
            &mut state.clone(),
            &crate::import::preview::SPEC,
            json!({ "items": codes }),
        )
        .unwrap_or_default();
        assert_eq!(preview["duplicates"][0]["existing"], json!(id.0));
        let done = apply(&mut state, &super::SPEC, json!({ "items": codes })).unwrap_or_default();
        assert_eq!(done["merged"], json!([id.0]));
        assert_eq!(done["created"].as_array().map(Vec::len), Some(1));
        let github = state.item(&id).cloned().unwrap_or_else(|| unreachable!());
        assert_eq!(github.fields["otp"].value.expose(), otp);
        assert_eq!(github.fields["password"].value.expose(), "hunter2");
    }
}
