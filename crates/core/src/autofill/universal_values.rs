use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::universal_memory as memory;
use super::universal_plan::Fill;
use crate::crypto::Totp;
use crate::items::layout;
use crate::items::structured::text;
use crate::model::{Item, ItemId, Script, Secret, State};
use crate::registry::{Env, FieldKind, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    // 비우면 app에 연결된 첫 항목(터미널 sudo 도우미가 쓴다)
    pub item: Option<ItemId>,
    pub app: Option<String>,
    #[serde(flatten)]
    pub fill: Fill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Then {
    Nothing,
    Tab,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Step {
    pub field: String,
    pub value: Secret,
    pub then: Then,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub item: ItemId,
    pub steps: Vec<Step>,
}

#[query(
    id = "autofill.universal-values",
    summary = "Give the Mac autofill helper the values to type",
    access = "reveal"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Output, OpError> {
    let id = match (&input.item, &input.app) {
        (Some(id), _) => id.clone(),
        (None, Some(app)) => memory::get(state, &memory::app(app)?)
            .and_then(|m| m.items.into_iter().find(|id| state.item(id).is_some()))
            .ok_or_else(|| OpError::Invalid(format!("no item is linked to {app}")))?,
        (None, None) => return Err(OpError::Invalid("give item or app".into())),
    };
    let item = state
        .item(&id)
        .filter(|i| i.in_use())
        .ok_or_else(|| OpError::NotFound(id.clone()))?;
    let steps = match &input.fill {
        Fill::Login => vec![
            step(item, "username", Then::Tab)?,
            step(item, "password", Then::Nothing)?,
        ],
        Fill::Username => vec![step(item, "username", Then::Nothing)?],
        Fill::Password => vec![step(item, "password", Then::Nothing)?],
        Fill::OneTimeCode => vec![code(item, env)?],
        Fill::Kind { kind } => vec![by_kind(item, kind)?],
        Fill::Field { field } => vec![by_field(item, field, env)?],
    };
    for step in &steps {
        crate::items::reveal::require_approval(item, &step.field, "autofill.universal-values", env)?;
    }
    Ok(Output { item: id, steps })
}

fn step(item: &Item, field: &str, then: Then) -> Result<Step, OpError> {
    let value = text(item, field);
    if value.is_empty() {
        return Err(OpError::Invalid(format!("{} has no {field}", item.title)));
    }
    Ok(Step {
        field: field.to_owned(),
        value: Secret::new(value),
        then,
    })
}

fn code(item: &Item, env: &Env) -> Result<Step, OpError> {
    let uri = text(item, "otp");
    if uri.is_empty() {
        return Err(OpError::Invalid(format!("{} has no one-time code", item.title)));
    }
    let totp = Totp::parse(uri).map_err(|e| OpError::Invalid(e.to_string()))?;
    let window = totp.window(env.now_ms / 1000);
    Ok(Step {
        field: "otp".into(),
        value: Secret::new(window.current.expose()),
        then: Then::Nothing,
    })
}

fn by_field(item: &Item, id: &str, env: &Env) -> Result<Step, OpError> {
    let spec = layout::spec(item)?;
    let field = layout::ordered(item, spec)
        .into_iter()
        .find(|f| f.id == id)
        .ok_or_else(|| OpError::Invalid(format!("{} has no {id}", item.title)))?;
    if field.kind == FieldKind::Totp {
        return code(item, env);
    }
    let raw = field.field.value.expose();
    // 이름과 주소는 JSON 값이라 사람이 읽는 첫 줄을 넣는다.
    let value = crate::items::fill::display(field.kind, raw)
        .into_iter()
        .next()
        .unwrap_or_else(|| raw.to_owned());
    if value.is_empty() {
        return Err(OpError::Invalid(format!("{} has no {id}", item.title)));
    }
    Ok(Step {
        field: id.to_owned(),
        value: Secret::new(value),
        then: Then::Nothing,
    })
}

fn by_kind(item: &Item, kind: &str) -> Result<Step, OpError> {
    let spec = layout::spec(item)?;
    layout::ordered(item, spec)
        .into_iter()
        .filter(|f| f.fill == Some(kind))
        .find_map(|f| {
            let value = crate::items::fill::value(f.kind, f.field.value.expose(), kind, Script::Hangul)?;
            Some(Step {
                field: f.id.to_owned(),
                value: Secret::new(value),
                then: Then::Nothing,
            })
        })
        .ok_or_else(|| OpError::Invalid(format!("{} has nothing for {kind}", item.title)))
}
