use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::{health, layout};
use crate::model::{ItemId, State};
use crate::registry::{Env, FieldKind, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    Expires,
    Remind,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Reminder {
    pub item: ItemId,
    pub title: String,
    pub field: String,
    pub label: String,
    // 1970-01-01부터 센 날 수. 알림 시각은 앱이 기기 시간대로 정한다.
    pub day: i64,
    pub reason: Reason,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub reminders: Vec<Reminder>,
}

// 만료일 칸, 그리고 사용자가 "알림"이라고 이름 붙인 날짜 칸. 날짜 말고 값은 내보내지 않는다.
#[query(
    id = "item.reminders",
    summary = "List expiry dates and reminder dates to notify about",
    access = "read"
)]
pub fn run(state: &State, _input: Input, _env: &Env) -> Result<Output, OpError> {
    let mut reminders = Vec::new();
    for item in state.items().filter(|i| i.in_use() && !i.draft) {
        let Ok(spec) = layout::spec(item) else { continue };
        for field in layout::ordered(item, spec) {
            if field.concealed || !matches!(field.kind, FieldKind::Date | FieldKind::MonthYear) {
                continue;
            }
            let label = field.label.to_lowercase();
            let expiry_fill = matches!(field.fill, Some(f) if f == "id-expiry" || f.starts_with("cc-exp"));
            let reason = if expiry_fill
                || field.id.contains("expir")
                || label.contains("만료")
                || label.contains("expir")
            {
                Reason::Expires
            } else if label.contains("알림") || label.contains("remind") {
                Reason::Remind
            } else {
                continue;
            };
            let Some(day) = health::expiry_day(field.field.value.expose()) else {
                continue;
            };
            reminders.push(Reminder {
                item: item.id.clone(),
                title: item.title.clone(),
                field: field.id.to_owned(),
                label: field.label.clone(),
                day,
                reason,
            });
        }
    }
    reminders.sort_by_key(|r| r.day);
    Ok(Output { reminders })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::apply;
    use crate::model::State;

    #[test]
    fn lists_expiry_and_reminder_dates() {
        let mut state = State::default();
        apply(
            &mut state,
            &crate::items::create::SPEC,
            json!({ "type": "card", "title": "카드", "fields": { "expiry": "2027-02" } }),
        );
        let note = apply(
            &mut state,
            &crate::items::create::SPEC,
            json!({ "type": "login", "title": "도메인" }),
        );
        let id = note.map_or_default(|o| o["id"].clone());
        apply(
            &mut state,
            &crate::items::add_field::SPEC,
            json!({ "item": id, "kind": "date", "label": "갱신 알림", "value": "2027-01-15" }),
        );
        apply(
            &mut state,
            &crate::items::add_field::SPEC,
            json!({ "item": id, "kind": "date", "label": "가입일", "value": "2020-01-01" }),
        );
        apply(
            &mut state,
            &crate::items::add_field::SPEC,
            json!({ "item": id, "kind": "date", "label": "비밀 알림", "value": "2027-03-01", "concealed": true }),
        );
        apply(
            &mut state,
            &crate::items::create::SPEC,
            json!({ "type": "drivers-license", "title": "면허", "fields": { "renewal-date": "2030-06-30" } }),
        );
        let archived = apply(
            &mut state,
            &crate::items::create::SPEC,
            json!({ "type": "card", "title": "보관한 카드", "fields": { "expiry": "2027-05" } }),
        );
        apply(
            &mut state,
            &crate::items::archive::SPEC,
            json!({ "id": archived.map_or_default(|o| o["id"].clone()), "archived": true }),
        );
        let out = apply(&mut state, &super::SPEC, json!({})).map_or_default(|o| o["reminders"].clone());
        let list = out.as_array().cloned().unwrap_or_default();
        assert_eq!(list.len(), 3);
        assert!(
            list.iter()
                .any(|r| r["title"] == "면허" && r["reason"] == "expires")
        );
        assert_eq!(list[0]["title"], "도메인");
        assert_eq!(list[0]["reason"], "remind");
        assert_eq!(list[1]["reason"], "expires");
        assert_eq!(list[1]["day"], 20_877);
    }
}
