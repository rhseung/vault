use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::{Field, Item, ItemId, State};
use crate::registry::OpError;

const FIELD_KIND: &str = "app-memory";
const MAX_ITEMS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Method {
    Ax,
    Keys,
    Paste,
    // 터미널에 Apple Events로 보낸다. 보안 키보드 입력이 켜져 있어도 들어간다(자동화 권한).
    Terminal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AppMemory {
    pub app: String,
    #[serde(default)]
    pub items: Vec<ItemId>,
    pub method: Option<Method>,
    #[serde(default)]
    pub failed: Vec<Method>,
}

impl AppMemory {
    pub fn new(app: &str) -> Self {
        Self {
            app: app.to_owned(),
            items: Vec::new(),
            method: None,
            failed: Vec::new(),
        }
    }

    pub fn link(&mut self, item: &ItemId) {
        self.items.retain(|i| i != item);
        self.items.insert(0, item.clone());
        self.items.truncate(MAX_ITEMS);
    }

    pub fn record(&mut self, method: Method, ok: bool) {
        if ok {
            self.method = Some(method);
            self.failed.retain(|m| *m != method);
        } else {
            if self.method == Some(method) {
                self.method = None;
            }
            if !self.failed.contains(&method) {
                self.failed.push(method);
            }
        }
    }
}

pub fn app(raw: &str) -> Result<String, OpError> {
    let app = raw.trim();
    if app.is_empty() || app.contains(char::is_whitespace) {
        return Err(OpError::Invalid(
            "app must be a bundle id like com.tinyspeck.slackmacgap".into(),
        ));
    }
    Ok(app.to_owned())
}

// 앱 하나가 설정 항목의 필드 하나다. 두 기기가 다른 앱을 배우면 필드 단위 병합으로 둘 다 남는다.
fn key(app: &str) -> String {
    format!("app {app}")
}

pub fn get(state: &State, app: &str) -> Option<AppMemory> {
    let field = state.settings()?.fields.get(&key(app))?;
    (field.kind.as_deref() == Some(FIELD_KIND))
        .then(|| serde_json::from_str(field.value.expose()).ok())
        .flatten()
}

pub fn all(state: &State) -> Vec<AppMemory> {
    let mut out: Vec<AppMemory> = state
        .settings()
        .into_iter()
        .flat_map(|s| s.fields.values())
        .filter(|f| f.kind.as_deref() == Some(FIELD_KIND))
        .filter_map(|f| serde_json::from_str(f.value.expose()).ok())
        .collect();
    out.sort_by(|a, b| a.app.cmp(&b.app));
    out
}

pub fn put(settings: &mut Item, memory: &AppMemory) -> Result<(), OpError> {
    let json = serde_json::to_string(memory).map_err(|_| OpError::Output)?;
    let mut field = Field::new(json);
    field.kind = Some(FIELD_KIND.to_owned());
    settings.fields.insert(key(&memory.app), field);
    Ok(())
}

pub fn remove(settings: &mut Item, app: &str) -> bool {
    settings.fields.remove(&key(app)).is_some()
}
