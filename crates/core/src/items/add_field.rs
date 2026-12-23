use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::layout::{self, Place};
use crate::model::{Effect, Field, ItemId, Secret, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub item: ItemId,
    // 타입 템플릿에 있는데 비어 있는 필드를 채울 때 그 필드 ID. 없으면 사용자 정의 필드를 만든다.
    pub template: Option<String>,
    pub kind: Option<String>,
    pub label: Option<String>,
    #[serde(default = "empty")]
    pub value: Secret,
    pub section: Option<String>,
    pub anchor: Option<String>,
    pub place: Option<Place>,
    pub concealed: Option<bool>,
    #[serde(default)]
    pub reauth: bool,
    pub fill: Option<String>,
    pub url_match: Option<String>,
}

fn empty() -> Secret {
    Secret::new("")
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub field: String,
}

#[action(id = "item.add-field", summary = "Add a field to an item", access = "write")]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let mut item = state
        .item(&input.item)
        .cloned()
        .ok_or_else(|| OpError::NotFound(input.item.clone()))?;
    let spec = layout::spec(&item)?;
    layout::materialize(&mut item, spec);

    let id = match &input.template {
        Some(template) => {
            let known = spec.field(template).ok_or_else(|| OpError::UnknownField {
                item_type: spec.id.into(),
                field: template.clone(),
            })?;
            if item.fields.contains_key(known.id) {
                return Err(OpError::Input);
            }
            known.id.to_owned()
        }
        None if input.kind.is_some() => env.fresh_id(),
        None => return Err(OpError::Input),
    };
    if let Some(kind) = &input.kind {
        layout::check_kind(kind)?;
    }
    if let Some(fill) = &input.fill {
        layout::check_fill(fill)?;
    }
    if let Some(mode) = &input.url_match {
        layout::check_url_match(mode)?;
    }
    if let Some(section) = &input.section {
        layout::ensure_section(&mut item, spec, section)?;
    }

    let anchor = input
        .anchor
        .as_deref()
        .map(|a| (a, input.place.unwrap_or(Place::After)));
    let position = layout::slot(&item, spec, None, input.section.as_deref(), anchor)?;
    let mut field = Field::new("");
    field.value = input.value;
    field.kind = input.kind;
    field.label = input.label;
    field.section = input.section;
    field.position = Some(position);
    field.concealed = input.concealed;
    field.reauth = input.reauth;
    field.fill = input.fill;
    field.url_match = input.url_match.filter(|m| m != "domain");
    item.fields.insert(id.clone(), field);
    item.updated_ms = env.now_ms;

    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(item))],
        output: Output { field: id },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::{apply, fields_in_order, login};
    use crate::registry::{Caller, Env, OpError};

    #[test]
    fn appends_a_custom_field() {
        let (state, id) = login();
        let input =
            json!({ "item": id, "kind": "concealed", "label": "PIN", "value": "1234", "reauth": true });
        let item = super::SPEC
            .run(&state, input, &Env::fixed(Caller::Human))
            .ok()
            .and_then(|o| o.effects.into_iter().next());
        let order = fields_in_order(item.as_ref());
        assert_eq!(order.last().map(String::as_str), Some("PIN"));
    }

    #[test]
    fn places_before_an_anchor() {
        let (state, id) = login();
        let input =
            json!({ "item": id, "kind": "text", "label": "Memo", "anchor": "password", "place": "before" });
        let item = super::SPEC
            .run(&state, input, &Env::fixed(Caller::Human))
            .ok()
            .and_then(|o| o.effects.into_iter().next());
        assert_eq!(fields_in_order(item.as_ref()), ["아이디", "Memo", "비밀번호"]);
    }

    #[test]
    fn fills_an_empty_template_field() {
        let (state, id) = login();
        let input =
            json!({ "item": id, "template": "otp", "value": "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP" });
        let outcome = super::SPEC.run(&state, input, &Env::fixed(Caller::Human));
        assert!(outcome.is_ok());
    }

    #[test]
    fn opens_an_unused_template_section() {
        let (mut state, id) = login();
        let input = json!({ "item": id, "kind": "text", "label": "Backup phone", "section": "two-factor" });
        assert!(apply(&mut state, &super::SPEC, input).is_some());
        assert!(
            state
                .item(&id)
                .is_some_and(|i| i.sections.contains_key("two-factor"))
        );
        let unknown = json!({ "item": id, "kind": "text", "label": "x", "section": "nope" });
        let outcome = super::SPEC.run(&state, unknown, &Env::fixed(Caller::Human));
        assert!(matches!(outcome, Err(OpError::Input)));
    }

    #[test]
    fn rejects_unknown_kinds_and_duplicates() {
        let (state, id) = login();
        let env = Env::fixed(Caller::Human);
        let bad_kind = super::SPEC.run(&state, json!({ "item": id, "kind": "hologram" }), &env);
        assert!(matches!(bad_kind, Err(OpError::Input)));
        let duplicate = super::SPEC.run(&state, json!({ "item": id, "template": "username" }), &env);
        assert!(matches!(duplicate, Err(OpError::Input)));
    }
}
