use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::{fill, layout};
use crate::model::{ItemId, State};
use crate::registry::{Env, FieldKind, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub id: ItemId,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: ItemId,
    #[serde(rename = "type")]
    pub item_type: String,
    pub title: String,
    pub tags: Vec<String>,
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub trashed_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub archived_ms: Option<u64>,
    pub sections: Vec<SectionView>,
    pub fields: Vec<FieldView>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SectionView {
    pub id: String,
    pub label: String,
}

// 숨김 필드는 사람에게도 값 없이 보낸다. 값은 reveal 권한이 있는 동작으로만 꺼낸다.
#[derive(Debug, Serialize, JsonSchema)]
pub struct FieldView {
    pub id: String,
    #[schemars(with = "String")]
    pub kind: FieldKind,
    pub label: String,
    pub section: Option<String>,
    pub concealed: bool,
    pub reauth: bool,
    pub custom: bool,
    pub fill: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url_match: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autosubmit: Option<bool>,
    pub value: Option<String>,
    // 이름과 주소처럼 값이 구조로 된 필드를 사람이 읽는 줄로 풀어 둔다. 숨김 필드는 값이 드러나지 않는 겉모양만 둔다.
    pub display: Vec<String>,
}

#[query(
    id = "item.get",
    summary = "Show an item without its concealed values",
    access = "read"
)]
pub fn run(state: &State, input: Input, _env: &Env) -> Result<Output, OpError> {
    let item = state
        .item(&input.id)
        .ok_or_else(|| OpError::NotFound(input.id.clone()))?;
    let spec = layout::spec(item)?;
    let sections = layout::section_order(item, spec)
        .into_iter()
        .map(|id| SectionView {
            label: layout::section_label(spec, &id, item.sections.get(&id)),
            id,
        })
        .collect();
    let fields = layout::ordered(item, spec)
        .into_iter()
        .map(|field| FieldView {
            id: field.id.to_owned(),
            kind: field.kind,
            label: field.label,
            section: field.section.map(str::to_owned),
            concealed: field.concealed,
            reauth: field.field.reauth,
            custom: field.template.is_none(),
            fill: field.fill.map(str::to_owned),
            url_match: field.field.url_match.clone(),
            autosubmit: field.field.autosubmit,
            value: (!field.concealed).then(|| fill::visible(field.kind, field.field.value.expose())),
            display: if field.concealed {
                fill::outline(field.kind, field.field.value.expose())
            } else {
                fill::display(field.kind, field.field.value.expose())
            },
        })
        .collect();
    Ok(Output {
        id: item.id.clone(),
        item_type: item.item_type.clone(),
        title: item.title.clone(),
        tags: item.tags.clone(),
        color: item.color.clone(),
        site: super::site_icon::shown_site(item),
        icon: super::site_icon::shown_icon(item),
        trashed_ms: item.trashed_ms,
        archived_ms: item.archived_ms,
        sections,
        fields,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::model::State;
    use crate::registry::{Caller, Env};

    #[test]
    fn hides_concealed_values() {
        let env = Env::fixed(Caller::Agent {
            name: "claude-code".into(),
        });
        let mut state = State::default();
        let created = crate::items::create::SPEC.run(
            &state,
            json!({ "type": "login", "title": "GitHub", "fields": { "username": "octo", "password": "hunter2" } }),
            &Env { approved: true, ..env.clone() },
        );
        for effect in created.iter().flat_map(|o| &o.effects) {
            state.apply(effect);
        }
        let output = super::SPEC
            .run(&state, json!({ "id": env.fresh_id() }), &env)
            .map(|o| o.output);
        let text = output.map_or_default(|v| v.to_string());
        assert!(text.contains("octo"));
        assert!(!text.contains("hunter2"));
    }

    #[test]
    fn a_text_field_can_be_concealed() {
        let (mut state, id) = crate::items::test_support::login();
        let added = crate::items::test_support::apply(
            &mut state,
            &crate::items::add_field::SPEC,
            json!({ "item": id, "kind": "text", "label": "Door", "value": "4321", "concealed": true }),
        );
        assert!(added.is_some());
        let text = super::SPEC
            .run(&state, json!({ "id": id }), &Env::fixed(Caller::Human))
            .map_or_default(|o| o.output.to_string());
        assert!(text.contains("Door"));
        assert!(!text.contains("4321"));
    }
}
