#![cfg(test)]

use serde_json::json;

use super::test_support::{apply, login};
use crate::model::State;
use crate::registry::{Caller, Env};

fn sections(state: &State, id: &serde_json::Value) -> Vec<String> {
    let out = super::get::SPEC.run(state, json!({ "id": id }), &Env::fixed(Caller::Human));
    out.map_or_default(|o| {
        o.output["sections"].as_array().map_or_default(|list| {
            list.iter()
                .filter_map(|s| s["label"].as_str().map(str::to_owned))
                .collect()
        })
    })
}

#[test]
fn adds_renames_moves_and_removes_sections() {
    let (mut state, id) = login();
    let id = json!(id);
    let a = apply(
        &mut state,
        &super::add_section::SPEC,
        json!({ "item": id, "label": "A" }),
    );
    let a = a.map_or_default(|o| o["section"].clone());
    let b = apply(
        &mut state,
        &super::add_section::SPEC,
        json!({ "item": id, "label": "B" }),
    );
    let b = b.map_or_default(|o| o["section"].clone());
    assert_eq!(sections(&state, &id), ["A", "B"]);

    apply(
        &mut state,
        &super::move_section::SPEC,
        json!({ "item": id, "section": b, "anchor": a, "place": "before" }),
    );
    assert_eq!(sections(&state, &id), ["B", "A"]);

    apply(
        &mut state,
        &super::edit_section::SPEC,
        json!({ "item": id, "section": a, "label": "Renamed" }),
    );
    assert_eq!(sections(&state, &id), ["B", "Renamed"]);

    apply(
        &mut state,
        &super::add_field::SPEC,
        json!({ "item": id, "kind": "text", "label": "x", "section": b }),
    );
    let removed = apply(
        &mut state,
        &super::remove_section::SPEC,
        json!({ "item": id, "section": b }),
    );
    assert_eq!(removed.map(|o| o["removed_fields"].clone()), Some(json!(1)));
    assert_eq!(sections(&state, &id), ["Renamed"]);
}
