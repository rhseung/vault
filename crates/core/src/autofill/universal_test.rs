#![cfg(test)]

use serde_json::{Value, json};

use crate::items::test_support::{apply, login};
use crate::model::State;
use crate::registry::{Caller, Env, OpError};

const OTP: &str = "otpauth://totp/GitHub:octo?secret=JBSWY3DPEHPK3PXP&issuer=GitHub";

fn plan(state: &State, input: Value) -> Result<Value, OpError> {
    super::universal_plan::SPEC
        .run(state, input, &Env::fixed(Caller::Human))
        .map(|o| o.output)
}

fn values(state: &State, input: Value) -> Result<Value, OpError> {
    super::universal_values::SPEC
        .run(state, input, &Env::fixed(Caller::Human))
        .map(|o| o.output)
}

fn with_website(state: &mut State, id: &str, url: &str) {
    apply(
        state,
        &crate::items::edit::SPEC,
        json!({ "id": id, "fields": { "website": url } }),
    );
}

#[test]
fn password_box_with_username_nearby_fills_both() -> Result<(), OpError> {
    let (state, _) = login();
    let out = plan(
        &state,
        json!({ "app": "com.example.chat", "focus": { "secure": true, "username_nearby": true } }),
    )?;
    assert_eq!(out["fill"], "login");
    let out = plan(
        &state,
        json!({ "app": "com.example.chat", "focus": { "secure": true } }),
    )?;
    assert_eq!(out["fill"], "password");
    let out = plan(
        &state,
        json!({ "app": "com.example.chat", "focus": { "label": "Verification code" } }),
    )?;
    assert_eq!(out["fill"], "one-time-code");
    let out = plan(
        &state,
        json!({ "app": "com.example.chat", "focus": { "label": "카드 번호" } }),
    )?;
    assert_eq!(out["fill"], "kind");
    assert_eq!(out["kind"], "cc-number");
    Ok(())
}

#[test]
fn longest_label_wins() {
    assert_eq!(
        super::universal_plan::classify("새 비밀번호"),
        Some("new-password")
    );
    assert_eq!(
        super::universal_plan::classify("Password"),
        Some("current-password")
    );
    assert_eq!(super::universal_plan::classify("Passwordless"), None);
    assert_eq!(super::universal_plan::classify(""), None);
}

#[test]
fn website_and_title_find_candidates_but_ask_before_filling() -> Result<(), OpError> {
    let (mut state, id) = login();
    with_website(&mut state, &id.0, "https://github.com/login");
    let browser = plan(
        &state,
        json!({ "app": "com.google.Chrome", "url": "https://gist.github.com/x", "focus": { "secure": true } }),
    )?;
    assert_eq!(browser["candidates"][0]["reason"], "website");
    assert_eq!(browser["candidates"][0]["subtitle"], "octo");
    assert_eq!(browser["direct"], false);
    assert_eq!(browser["ask_to_link"], true);

    let desktop = plan(
        &state,
        json!({ "app": "com.github.GitHubClient", "app_name": "GitHub Desktop", "focus": {} }),
    )?;
    assert_eq!(desktop["candidates"][0]["reason"], "title");
    let other = plan(
        &state,
        json!({ "app": "com.example.other", "app_name": "Other", "focus": {} }),
    )?;
    assert_eq!(other["candidates"], json!([]));
    Ok(())
}

#[test]
fn every_website_on_the_login_matches_the_page() -> Result<(), OpError> {
    let (mut state, id) = login();
    with_website(&mut state, &id.0, "https://github.com");
    apply(
        &mut state,
        &crate::items::add_field::SPEC,
        json!({ "item": id, "kind": "url", "label": "웹사이트", "value": "https://ghe.example.com" }),
    );
    let out = plan(
        &state,
        json!({ "app": "com.google.Chrome", "url": "https://login.ghe.example.com/session", "focus": { "secure": true } }),
    )?;
    assert_eq!(out["candidates"][0]["reason"], "website");
    Ok(())
}

#[test]
fn a_linked_item_fills_directly_and_the_working_method_goes_first() -> Result<(), OpError> {
    let (mut state, id) = login();
    let app = "com.tinyspeck.slackmacgap";
    apply(
        &mut state,
        &super::universal_result::SPEC,
        json!({ "app": app, "item": id, "link": true, "method": "ax", "ok": false }),
    );
    apply(
        &mut state,
        &super::universal_result::SPEC,
        json!({ "app": app, "method": "paste", "ok": true }),
    );
    let out = plan(
        &state,
        json!({ "app": app, "focus": { "secure": true }, "electron": true }),
    )?;
    assert_eq!(out["direct"], true);
    assert_eq!(out["ask_to_link"], false);
    assert_eq!(out["candidates"][0]["reason"], "linked");
    assert_eq!(out["methods"], json!(["paste", "keys", "ax"]));
    assert_eq!(out["manual_accessibility"], true);
    assert_eq!(state.items().count(), 1);

    let secure = plan(&state, json!({ "app": app, "focus": {}, "secure_input": true }))?;
    assert_eq!(secure["methods"], json!(["paste", "ax"]));

    let forgot = apply(&mut state, &super::universal_forget::SPEC, json!({ "app": app }));
    assert_eq!(forgot.map(|o| o["forgot"].clone()), Some(json!(true)));
    let fresh = plan(&state, json!({ "app": app, "focus": {} }))?;
    assert_eq!(fresh["methods"], json!(["ax", "keys", "paste"]));
    Ok(())
}

#[test]
fn pressing_again_after_signing_in_fills_the_code() -> Result<(), OpError> {
    let (mut state, id) = login();
    apply(
        &mut state,
        &crate::items::edit::SPEC,
        json!({ "id": id, "fields": { "otp": OTP } }),
    );
    let out = plan(
        &state,
        json!({ "app": "com.example.chat", "focus": {}, "recent": id }),
    )?;
    assert_eq!(out["fill"], "one-time-code");
    assert_eq!(out["candidates"].as_array().map(Vec::len), Some(1));
    assert_eq!(out["direct"], true);
    let code = values(&state, json!({ "item": id, "fill": "one-time-code" }))?;
    assert_eq!(code["steps"][0]["value"].as_str().map(str::len), Some(6));
    Ok(())
}

#[test]
fn values_type_username_tab_password() -> Result<(), OpError> {
    let (mut state, id) = login();
    let out = values(&state, json!({ "item": id, "fill": "login" }))?;
    assert_eq!(out["steps"][0]["field"], "username");
    assert_eq!(out["steps"][0]["then"], "tab");
    assert_eq!(out["steps"][1]["value"], "hunter2");

    let missing = values(&state, json!({ "app": "sudo", "fill": "password" }));
    assert!(matches!(missing, Err(OpError::Invalid(_))));
    apply(
        &mut state,
        &super::universal_result::SPEC,
        json!({ "app": "sudo", "item": id, "link": true }),
    );
    let sudo = values(&state, json!({ "app": "sudo", "fill": "password" }))?;
    assert_eq!(sudo["steps"][0]["value"], "hunter2");
    Ok(())
}

#[test]
fn app_memory_from_two_macs_merges() -> Result<(), OpError> {
    let (base, id) = login();
    let mut mac = base.clone();
    let mut other = base.clone();
    apply(
        &mut mac,
        &super::universal_result::SPEC,
        json!({ "app": "a.app", "item": id, "link": true }),
    );
    apply(
        &mut other,
        &super::universal_result::SPEC,
        json!({ "app": "b.app", "method": "keys", "ok": true }),
    );
    let pair = mac.settings().zip(other.settings()).ok_or(OpError::Output)?;
    let merged = crate::sync::merge::merge(pair.0, pair.1);
    let mut state = base;
    state.apply(&crate::model::Effect::PutItem(Box::new(merged)));
    let apps = super::universal_apps::SPEC.run(&state, json!({}), &Env::fixed(Caller::Human))?;
    assert_eq!(apps.output["apps"].as_array().map(Vec::len), Some(2));
    Ok(())
}

#[test]
fn permission_names_follow_the_macos_version() -> Result<(), OpError> {
    let name = |os: &str| {
        super::universal_permission::SPEC
            .run(&State::default(), json!({ "os": os }), &Env::fixed(Caller::Human))
            .map(|o| o.output["name"].clone())
    };
    assert_eq!(name("26.4")?, "손쉬운 사용");
    assert_eq!(name("27.1")?, "Device Control and Data Access");
    assert_eq!(name("27.3")?, "System and App Protection Override");
    assert!(name("soon").is_err());
    Ok(())
}

#[test]
fn bad_app_ids_are_refused() {
    let (state, _) = login();
    assert!(plan(&state, json!({ "app": "", "focus": {} })).is_err());
}

#[test]
fn terminals_get_the_password_through_apple_events() -> Result<(), OpError> {
    let (state, _) = login();
    let out = plan(
        &state,
        json!({ "app": "com.apple.Terminal", "focus": {}, "secure_input": true }),
    )?;
    assert_eq!(out["fill"], "password");
    assert_eq!(out["methods"], json!(["terminal", "paste"]));
    let out = plan(
        &state,
        json!({ "app": "com.googlecode.iterm2", "focus": { "label": "Verification code" } }),
    )?;
    assert_eq!(out["fill"], "one-time-code");
    Ok(())
}

#[test]
fn the_palette_types_one_field_at_a_time() -> Result<(), OpError> {
    let (mut state, id) = login();
    let out = values(
        &state,
        json!({ "item": id, "fill": "field", "field": "password" }),
    )?;
    assert_eq!(out["steps"][0]["value"], "hunter2");
    assert_eq!(out["steps"][0]["then"], "nothing");
    apply(
        &mut state,
        &crate::items::edit::SPEC,
        json!({ "id": id, "fields": { "otp": OTP } }),
    );
    let code = values(&state, json!({ "item": id, "fill": "field", "field": "otp" }))?;
    assert_eq!(code["steps"][0]["value"].as_str().map(str::len), Some(6));
    let missing = values(&state, json!({ "item": id, "fill": "field", "field": "notes" }));
    assert!(matches!(missing, Err(OpError::Invalid(_))));
    Ok(())
}
