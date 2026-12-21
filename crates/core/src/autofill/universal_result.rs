use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::universal_memory::{self as memory, AppMemory, Method};
use crate::autofill::rule;
use crate::model::{Effect, ItemId, State};
use crate::registry::{Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub app: String,
    pub method: Option<Method>,
    #[serde(default)]
    pub ok: bool,
    // 항목 ID나 제목
    pub item: Option<String>,
    // 사람이 "이 앱에 연결"을 골랐을 때만 항목을 기억한다.
    #[serde(default)]
    pub link: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub memory: AppMemory,
}

#[action(
    id = "autofill.universal-result",
    summary = "Remember how a fill went in an app",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let app = memory::app(&input.app)?;
    let before = memory::get(state, &app);
    let mut memory = before.clone().unwrap_or_else(|| AppMemory::new(&app));
    if let Some(method) = input.method {
        memory.record(method, input.ok);
    }
    if input.link
        && let Some(item) = &input.item
    {
        let found = crate::refs::read::find_item(state, item)?
            .ok_or_else(|| OpError::NotFound(ItemId(item.clone())))?;
        memory.link(&found.id);
    }
    if before.as_ref() == Some(&memory) || (before.is_none() && memory == AppMemory::new(&app)) {
        return Ok(Change {
            effects: Vec::new(),
            output: Output { memory },
        });
    }
    let mut settings = rule::settings(state, env.now_ms);
    memory::put(&mut settings, &memory)?;
    settings.updated_ms = env.now_ms;
    Ok(Change {
        effects: vec![Effect::PutItem(Box::new(settings))],
        output: Output { memory },
    })
}
