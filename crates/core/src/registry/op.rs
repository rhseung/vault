use schemars::Schema;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::{ApprovalRequest, Caller, Env, FieldKind, ItemTypeSpec, OpError};
use crate::model::{Effect, Field, State};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum OpKind {
    Action,
    Query,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Access {
    Read,
    Write,
    // 지우거나 덮어써서 되돌릴 수 없는 쓰기. CLI는 --force를, MCP는 destructiveHint를 붙인다.
    Destroy,
    Reveal,
}

#[derive(Debug)]
pub struct Change<O> {
    pub effects: Vec<Effect>,
    pub output: O,
}

#[derive(Debug)]
pub struct Outcome {
    pub effects: Vec<Effect>,
    pub output: Value,
}

impl Outcome {
    pub fn new(effects: Vec<Effect>, output: &impl Serialize) -> Result<Self, OpError> {
        let output = serde_json::to_value(output).map_err(|_| OpError::Output)?;
        Ok(Self { effects, output })
    }
}

#[derive(Debug)]
pub struct OpSpec {
    pub id: &'static str,
    pub summary: &'static str,
    pub kind: OpKind,
    pub access: Access,
    pub input_schema: fn() -> Schema,
    pub output_schema: fn() -> Schema,
    pub call: fn(&State, Value, &Env) -> Result<Outcome, OpError>,
}

impl OpSpec {
    pub fn run(&self, state: &State, input: Value, env: &Env) -> Result<Outcome, OpError> {
        if let Caller::Agent { .. } = env.caller {
            match self.access {
                Access::Reveal => {
                    return Err(OpError::Denied {
                        op: self.id.to_owned(),
                    });
                }
                Access::Write | Access::Destroy if !env.approved => {
                    return Err(OpError::NeedsApproval(ApprovalRequest {
                        op: self.id.to_owned(),
                        caller: env.caller.clone(),
                    }));
                }
                Access::Read | Access::Write | Access::Destroy => {}
            }
        }
        let mut outcome = (self.call)(state, input, env)?;
        for effect in &mut outcome.effects {
            if let Effect::PutItem(item) = effect {
                let before = state.record(&item.id);
                item.stamp(before, &env.hlc);
                if let Some(before) = before {
                    let spec = super::item_type(&item.item_type);
                    item.remember(before, |id, field| keeps_history(spec, id, field));
                }
            }
        }
        Ok(outcome)
    }

    pub fn path(&self) -> impl Iterator<Item = &'static str> {
        self.id.split('.')
    }
}

fn keeps_history(spec: Option<&ItemTypeSpec>, id: &str, field: &Field) -> bool {
    let kind = field
        .kind
        .as_deref()
        .and_then(|k| k.parse::<FieldKind>().ok())
        .or_else(|| spec.and_then(|s| s.field(id)).map(|f| f.kind));
    matches!(
        kind,
        Some(
            FieldKind::Password
                | FieldKind::Concealed
                | FieldKind::ConcealedMultiline
                | FieldKind::Pin
                | FieldKind::Totp
        )
    )
}

// serde_json의 오류 문구에는 입력 값이 그대로 들어가므로 바깥으로 넘기지 않는다.
pub fn decode_input<T: DeserializeOwned>(input: Value) -> Result<T, OpError> {
    serde_json::from_value(input).map_err(|_| OpError::Input)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{Access, OpKind, OpSpec, Outcome};
    use crate::model::State;
    use crate::registry::{Caller, Env, OpError};

    const REVEAL: OpSpec = OpSpec {
        id: "test.reveal",
        summary: "",
        kind: OpKind::Query,
        access: Access::Reveal,
        input_schema: || schemars::schema_for!(()),
        output_schema: || schemars::schema_for!(()),
        call: |_, _, _| Outcome::new(Vec::new(), &Value::Null),
    };

    #[test]
    fn agents_never_get_reveal_ops() {
        let mut env = Env::fixed(Caller::Agent {
            name: "claude-code".into(),
        });
        env.approved = true;
        let result = REVEAL.run(&State::default(), json!(null), &env);
        assert!(matches!(result, Err(OpError::Denied { .. })));
    }

    #[test]
    fn humans_get_reveal_ops() {
        let env = Env::fixed(Caller::Human);
        assert!(REVEAL.run(&State::default(), json!(null), &env).is_ok());
    }

    #[test]
    fn input_errors_do_not_echo_values() {
        let err = super::decode_input::<u32>(json!("hunter2")).err();
        assert!(matches!(err, Some(OpError::Input)));
        assert!(!format!("{err:?}").contains("hunter2"));
    }
}
