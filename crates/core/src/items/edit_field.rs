use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::layout;
use crate::model::{Effect, ItemId, Secret, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub item: ItemId,
    pub field: String,
    pub value: Option<Secret>,
    pub label: Option<String>,
    pub kind: Option<String>,
    pub concealed: Option<bool>,
    pub reauth: Option<bool>,
    // 빈 문자열은 채울 종류를 지워 라벨로 찾기로 되돌린다.
    pub fill: Option<String>,
    // URL 필드를 페이지 주소와 맞추는 방식: domain(기본), host, exact, regex, never. 빈 문자열은 기본으로 되돌린다.
    pub url_match: Option<String>,
    // URL 필드에서 채운 뒤 제출할지: always, never. 빈 문자열은 설정의 기본값으로 되돌린다.
    pub autosubmit: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {}

#[action(
    id = "item.edit-field",
    summary = "Change a field's value, label, kind, fill kind or protection",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let mut item = state
        .item(&input.item)
        .cloned()
        .ok_or_else(|| OpError::NotFound(input.item.clone()))?;
    let spec = layout::spec(&item)?;
    layout::materialize(&mut item, spec);
    if let Some(kind) = &input.kind {
        layout::check_kind(kind)?;
    }
    if let Some(fill) = input.fill.as_deref().filter(|f| !f.is_empty()) {
        layout::check_fill(fill)?;
    }
    if let Some(mode) = input.url_match.as_deref().filter(|m| !m.is_empty()) {
        layout::check_url_match(mode)?;
    }
    let autosubmit = match input.autosubmit.as_deref() {
        None => None,
        Some("") => Some(None),
        Some("always") => Some(Some(true)),
        Some("never") => Some(Some(false)),
        Some(other) => return Err(OpError::Invalid(format!("unknown autosubmit `{other}`"))),
    };
    let field = item
        .fields
        .get_mut(&input.field)
        .ok_or_else(|| OpError::UnknownField {
            item_type: spec.id.into(),
            field: input.field.clone(),
        })?;
    if let Some(value) = input.value {
        field.value = value;
    }
    if let Some(label) = input.label {
        field.label = Some(label);
    }
    if let Some(kind) = input.kind {
        field.kind = Some(kind);
    }
    if let Some(concealed) = input.concealed {
        field.concealed = Some(concealed);
    }
    if let Some(reauth) = input.reauth {
        field.reauth = reauth;
    }
    if let Some(fill) = input.fill {
        field.fill = (!fill.is_empty()).then_some(fill);
    }
    if let Some(autosubmit) = autosubmit {
        field.autosubmit = autosubmit;
    }
    if let Some(mode) = input.url_match {
        field.url_match = (!mode.is_empty() && mode != "domain").then_some(mode);
    }
    item.updated_ms = env.now_ms;
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(item))],
        output: Output {},
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::{apply, login, put};
    use crate::model::State;
    use crate::registry::{Caller, Env, OpError};

    #[test]
    fn relabels_and_protects_a_template_field() {
        let (state, id) = login();
        let input =
            json!({ "item": id, "field": "username", "label": "Email", "concealed": true, "reauth": true });
        let outcome = super::SPEC.run(&state, input, &Env::fixed(Caller::Human));
        let effect = outcome.ok().and_then(|o| o.effects.into_iter().next());
        let field = put(effect.as_ref()).and_then(|item| item.fields.get("username").cloned());
        assert!(
            field.is_some_and(|f| f.label.as_deref() == Some("Email")
                && f.concealed == Some(true)
                && f.reauth)
        );
    }

    #[test]
    fn rejects_missing_fields() {
        let (state, id) = login();
        let input = json!({ "item": id, "field": "nope", "label": "x" });
        let outcome = super::SPEC.run(&state, input, &Env::fixed(Caller::Human));
        assert!(matches!(outcome, Err(OpError::UnknownField { .. })));
    }

    #[test]
    fn sets_and_clears_the_fill_kind() {
        let (mut state, id) = login();
        let fill = |state: &State| {
            state
                .item(&id)
                .and_then(|i| i.fields.get("username"))
                .and_then(|f| f.fill.clone())
        };
        apply(
            &mut state,
            &super::SPEC,
            json!({ "item": id, "field": "username", "fill": "student-id" }),
        );
        assert_eq!(fill(&state).as_deref(), Some("student-id"));

        let unknown = json!({ "item": id, "field": "username", "fill": "favourite-colour" });
        let outcome = super::SPEC.run(&state, unknown, &Env::fixed(Caller::Human));
        assert!(matches!(outcome, Err(OpError::Input)));

        apply(
            &mut state,
            &super::SPEC,
            json!({ "item": id, "field": "username", "fill": "" }),
        );
        assert_eq!(fill(&state), None);
    }

    #[test]
    fn sets_the_url_match_mode() {
        let (mut state, id) = login();
        let mode = |state: &State| {
            state
                .item(&id)
                .and_then(|i| i.fields.get("website"))
                .and_then(|f| f.url_match.clone())
        };
        apply(
            &mut state,
            &crate::items::add_field::SPEC,
            json!({ "item": id, "template": "website", "value": "https://github.com" }),
        );
        apply(
            &mut state,
            &super::SPEC,
            json!({ "item": id, "field": "website", "url_match": "host" }),
        );
        assert_eq!(mode(&state).as_deref(), Some("host"));
        let bad = json!({ "item": id, "field": "website", "url_match": "fuzzy" });
        let outcome = super::SPEC.run(&state, bad, &Env::fixed(Caller::Human));
        assert!(matches!(outcome, Err(OpError::Input)));
        apply(
            &mut state,
            &super::SPEC,
            json!({ "item": id, "field": "website", "url_match": "domain" }),
        );
        assert_eq!(mode(&state), None);
    }
}
