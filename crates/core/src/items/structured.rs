use crate::model::{DEFAULT_PROFILE, DbConnection, EnvTable, Field, Item, Secret};
use crate::registry::{FieldKind, OpError};

use super::layout;

pub fn text<'a>(item: &'a Item, id: &str) -> &'a str {
    item.fields.get(id).map_or("", |f| f.value.expose())
}

// 로그인에는 웹사이트를 여러 개 둘 수 있다. 기본 웹사이트 칸과 url 종류의 사용자 정의 칸을 화면 순서대로 모은다.
pub fn websites(item: &Item) -> Vec<&str> {
    let Ok(spec) = layout::spec(item) else {
        return Vec::new();
    };
    layout::ordered(item, spec)
        .into_iter()
        .filter(|f| f.kind == FieldKind::Url)
        .map(|f| f.field.value.expose().trim())
        .filter(|v| !v.is_empty())
        .collect()
}

pub fn set(item: &mut Item, id: &str, value: Secret) -> bool {
    let field = item.fields.entry(id.to_owned()).or_insert_with(|| Field::new(""));
    if field.value == value {
        return false;
    }
    field.value = value;
    true
}

fn expect(item: &Item, item_type: &str) -> Result<(), OpError> {
    if item.item_type == item_type {
        Ok(())
    } else {
        Err(OpError::Invalid(format!(
            "{} is not a {item_type} item",
            item.title
        )))
    }
}

pub fn env_table(item: &Item) -> Result<EnvTable, OpError> {
    expect(item, "env-bundle")?;
    EnvTable::parse(text(item, "variables"))
        .ok_or_else(|| OpError::Invalid(format!("{} has unreadable variables", item.title)))
}

pub fn profile(item: &Item, wanted: Option<&str>) -> String {
    wanted
        .filter(|p| !p.is_empty())
        .or_else(|| Some(text(item, "profile")).filter(|p| !p.is_empty()))
        .unwrap_or(DEFAULT_PROFILE)
        .to_owned()
}

pub fn connection(item: &Item) -> Result<DbConnection, OpError> {
    expect(item, "database")?;
    let password = text(item, "password");
    Ok(DbConnection {
        engine: text(item, "engine").to_owned(),
        host: text(item, "host").to_owned(),
        port: text(item, "port").trim().parse().ok(),
        user: text(item, "user").to_owned(),
        password: (!password.is_empty()).then(|| Secret::new(password)),
        database: text(item, "database").to_owned(),
        path: text(item, "path").to_owned(),
        ssl_mode: text(item, "ssl-mode").to_owned(),
    })
}

pub fn apply_connection(item: &mut Item, db: &DbConnection) -> Vec<String> {
    let port = db.port.map_or_default(|p| p.to_string());
    let values = [
        ("engine", db.engine.as_str()),
        ("host", db.host.as_str()),
        ("port", port.as_str()),
        ("user", db.user.as_str()),
        ("password", db.password.as_ref().map_or("", Secret::expose)),
        ("database", db.database.as_str()),
        ("path", db.path.as_str()),
        ("ssl-mode", db.ssl_mode.as_str()),
    ];
    let mut changed = Vec::new();
    for (id, value) in values {
        if (!value.is_empty() || item.fields.contains_key(id)) && set(item, id, Secret::new(value)) {
            changed.push(id.to_owned());
        }
    }
    changed
}
