#![cfg(test)]

use std::cell::Cell;

use serde_json::{Value, json};

use super::layout;
use crate::model::{Effect, Item, ItemId, State};
use crate::registry::{Caller, Env, OpSpec};

pub fn login() -> (State, ItemId) {
    let mut state = State::default();
    let env = Env::fixed(Caller::Human);
    let created = super::create::SPEC.run(
        &state,
        json!({ "type": "login", "title": "GitHub", "fields": { "username": "octo", "password": "hunter2" } }),
        &env,
    );
    for effect in created.iter().flat_map(|o| &o.effects) {
        state.apply(effect);
    }
    (state, ItemId(env.fresh_id()))
}

pub fn bundle(state: &mut State) -> String {
    let created = apply(
        state,
        &super::create::SPEC,
        json!({ "type": "env-bundle", "title": "shop", "fields": { "project": "shop" } }),
    );
    created.map_or_default(|o| o["id"].as_str().unwrap_or_default().to_owned())
}

pub fn apply(state: &mut State, op: &OpSpec, input: Value) -> Option<Value> {
    thread_local!(static CALLS: Cell<u8> = const { Cell::new(1) });
    let call = CALLS.with(|c| {
        c.set(c.get().wrapping_add(1));
        c.get()
    });
    let env = Env {
        seed: [call; 16],
        ..Env::fixed(Caller::Human)
    };
    let outcome = op.run(state, input, &env).ok()?;
    for effect in &outcome.effects {
        state.apply(effect);
    }
    Some(outcome.output)
}

pub fn put(effect: Option<&Effect>) -> Option<&Item> {
    match effect {
        Some(Effect::PutItem(item)) => Some(item),
        _ => None,
    }
}

pub fn fields_in_order(effect: Option<&Effect>) -> Vec<String> {
    put(effect).map_or_default(|item| {
        layout::spec(item)
            .map_or_default(|spec| layout::ordered(item, spec).into_iter().map(|f| f.label).collect())
    })
}
