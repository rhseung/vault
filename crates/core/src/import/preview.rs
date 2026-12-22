use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::draft::{self, Draft};
use crate::model::{ItemId, State};
use crate::registry::{self, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub items: Vec<Draft>,
}

#[derive(Debug, Default, Serialize, JsonSchema)]
pub struct Output {
    pub total: usize,
    pub by_type: BTreeMap<String, usize>,
    pub converted: Vec<Converted>,
    pub custom_fields: usize,
    pub duplicates: Vec<Duplicate>,
    pub unsupported: Vec<Unsupported>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Converted {
    pub from: String,
    pub to: String,
    pub count: usize,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Duplicate {
    pub index: usize,
    pub title: String,
    pub existing: ItemId,
    pub existing_title: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Unsupported {
    pub index: usize,
    pub title: String,
    pub reason: String,
}

#[query(
    id = "import.preview",
    summary = "Count what an import would bring in and find duplicates, without values",
    access = "read"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Output, OpError> {
    let mut out = Output {
        total: input.items.len(),
        ..Output::default()
    };
    let mut converted: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut seen = existing_keys(state);
    let mut counter = 0u64;
    let mut next_id = || {
        counter += 1;
        env.derived_id(counter)
    };
    for (index, draft) in input.items.iter().enumerate() {
        let item = match draft::to_item(draft, ItemId(format!("preview-{index}")), env, &mut next_id) {
            Ok(item) => item,
            Err(error) => {
                out.unsupported.push(Unsupported {
                    index,
                    title: draft.title.clone(),
                    reason: error.to_string(),
                });
                continue;
            }
        };
        *out.by_type.entry(item.item_type.clone()).or_default() += 1;
        out.custom_fields += item.fields.values().filter(|f| f.label.is_some()).count();
        if let Some(from) = &draft.source_type {
            let to =
                registry::item_type(&item.item_type).map_or(item.item_type.clone(), |s| s.name.ko.to_owned());
            if !from.eq_ignore_ascii_case(&to) && !from.eq_ignore_ascii_case(&item.item_type) {
                *converted
                    .entry((from.clone(), item.item_type.clone()))
                    .or_default() += 1;
            }
        }
        let key = draft::duplicate_key(&item);
        let found = seen
            .get(&key)
            .or_else(|| draft::attach_key(&item).and_then(|k| seen.get(&k)));
        match found {
            Some((id, title)) => out.duplicates.push(Duplicate {
                index,
                title: item.title.clone(),
                existing: id.clone(),
                existing_title: title.clone(),
            }),
            None => {
                seen.insert(key, (item.id.clone(), item.title.clone()));
            }
        }
    }
    out.converted = converted
        .into_iter()
        .map(|((from, to), count)| Converted { from, to, count })
        .collect();
    Ok(out)
}

pub fn existing_keys(state: &State) -> BTreeMap<String, (ItemId, String)> {
    let mut out = BTreeMap::new();
    for item in state.items().filter(|item| item.trashed_ms.is_none()) {
        let entry = (item.id.clone(), item.title.clone());
        for key in draft::attach_keys(item) {
            out.entry(key).or_insert_with(|| entry.clone());
        }
        out.insert(draft::duplicate_key(item), entry);
    }
    out
}
