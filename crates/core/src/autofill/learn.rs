use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::rule::{self, SiteRule, Target};
use crate::model::{Effect, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub host: String,
    // 칸을 가리키는 표시. 확장이 id, name, 라벨 순으로 만든다.
    pub signature: String,
    #[serde(flatten)]
    pub target: Target,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub rule: SiteRule,
}

#[action(
    id = "autofill.learn",
    summary = "Remember which field fills a box on a site",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    rule::check(state, &input.target)?;
    let rule = SiteRule {
        host: rule::host(&input.host)?,
        signature: rule::signature(&input.signature)?,
        target: input.target,
    };
    let mut settings = rule::settings(state, env.now_ms);
    if rule::all(state).contains(&rule) {
        return Ok(Change {
            effects: Vec::new(),
            output: Output { rule },
        });
    }
    rule::put(&mut settings, &rule)?;
    settings.updated_ms = env.now_ms;
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(settings))],
        output: Output { rule },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::autofill::rule;
    use crate::items::test_support::{apply, login};
    use crate::model::State;

    #[test]
    fn remembers_a_box_and_stays_out_of_the_list() {
        let (mut state, id) = login();
        let learned = apply(
            &mut state,
            &super::SPEC,
            json!({ "host": "Portal.Example.ac.kr", "signature": "name:stdNo", "fill": "field", "item": id, "field": "username" }),
        );
        assert!(learned.is_some());
        let rules = rule::all(&state);
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].host, "portal.example.ac.kr");
        assert_eq!(state.items().count(), 1);
        assert!(state.settings().is_some());
    }

    #[test]
    fn learning_the_same_box_twice_keeps_one_rule() {
        let mut state = State::default();
        for kind in ["student-id", "employee-id"] {
            apply(
                &mut state,
                &super::SPEC,
                json!({ "host": "a.example", "signature": "id:no", "fill": "kind", "kind": kind }),
            );
        }
        let rules = rule::all(&state);
        assert_eq!(rules.len(), 1);
        assert_eq!(
            rules[0].target,
            rule::Target::Kind {
                kind: "employee-id".into()
            }
        );
    }

    #[test]
    fn rejects_unknown_kinds_and_fields() {
        let (mut state, id) = login();
        let kind = apply(
            &mut state,
            &super::SPEC,
            json!({ "host": "a.example", "signature": "id:x", "fill": "kind", "kind": "shoe-size" }),
        );
        assert!(kind.is_none());
        let field = apply(
            &mut state,
            &super::SPEC,
            json!({ "host": "a.example", "signature": "id:x", "fill": "field", "item": id, "field": "nope" }),
        );
        assert!(field.is_none());
    }

    #[test]
    fn two_devices_learning_different_boxes_merge() {
        let mut base = State::default();
        apply(
            &mut base,
            &crate::autofill::ignore::SPEC,
            json!({ "host": "a.example", "signature": "id:zero" }),
        );
        let mut mac = base.clone();
        let mut phone = base.clone();
        apply(
            &mut mac,
            &super::SPEC,
            json!({ "host": "a.example", "signature": "id:one", "fill": "kind", "kind": "student-id" }),
        );
        apply(
            &mut phone,
            &super::SPEC,
            json!({ "host": "a.example", "signature": "id:two", "fill": "kind", "kind": "employee-id" }),
        );
        let pair = mac.settings().zip(phone.settings());
        assert!(pair.is_some());
        let Some((a, b)) = pair else { return };
        let merged = crate::sync::merge::merge(a, b);
        let mut state = State::default();
        state.apply(&crate::model::Effect::PutItem(Box::new(merged)));
        assert_eq!(rule::all(&state).len(), 3);
    }
}
