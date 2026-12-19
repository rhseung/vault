use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::{layout, structured};
use crate::model::{DbConnection, Effect, Item, ItemId, Secret, State};
use crate::registry::{self, Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    // 비우면 새 데이터베이스 아이템을 만든다.
    pub id: Option<ItemId>,
    pub title: Option<String>,
    pub url: Secret,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub id: ItemId,
    pub created: bool,
    pub changed: Vec<String>,
}

#[action(
    id = "item.db-from-url",
    summary = "Fill a database item from a connection URL",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let db = DbConnection::parse_url(input.url.expose()).map_err(|e| OpError::Invalid(e.to_string()))?;
    let spec = registry::item_type("database").ok_or_else(|| OpError::UnknownItemType("database".into()))?;
    let (mut item, created) = if let Some(id) = &input.id {
        let item = state
            .item(id)
            .cloned()
            .ok_or_else(|| OpError::NotFound(id.clone()))?;
        structured::connection(&item)?;
        (item, false)
    } else {
        let title = input.title.clone().unwrap_or_else(|| default_title(&db));
        (
            Item::new(ItemId(env.fresh_id()), spec.id, title, env.now_ms),
            true,
        )
    };
    let changed = structured::apply_connection(&mut item, &db);
    if let Some(title) = input.title.filter(|t| !created && *t != item.title) {
        item.title = title;
    }
    layout::materialize(&mut item, spec);
    item.updated_ms = env.now_ms;
    let id = item.id.clone();
    let effects = if created || !changed.is_empty() {
        vec![Effect::PutItem(Box::new(item))]
    } else {
        Vec::new()
    };
    Ok(Change {
        effects,
        output: Output { id, created, changed },
    })
}

fn default_title(db: &DbConnection) -> String {
    match (db.database.as_str(), db.host.as_str()) {
        ("", "") => db.path.rsplit('/').next().unwrap_or(&db.engine).to_owned(),
        ("", host) => host.to_owned(),
        (database, _) => database.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::apply;
    use crate::model::State;
    use crate::registry::{Caller, Env};

    #[test]
    fn round_trips_through_an_item() {
        let mut state = State::default();
        let created = apply(
            &mut state,
            &super::SPEC,
            json!({ "url": "postgres://app:s3cret@db.example.test/shop?sslmode=require" }),
        );
        let id = created
            .as_ref()
            .map_or_default(|o| o["id"].as_str().unwrap_or_default().to_owned());
        assert_eq!(created.map(|o| o["created"].clone()), Some(json!(true)));
        let shown = crate::items::get::SPEC
            .run(&state, json!({ "id": id }), &Env::fixed(Caller::Human))
            .map_or_default(|o| o.output.to_string());
        assert!(shown.contains("\"title\":\"shop\"") && shown.contains("5432"));
        assert!(!shown.contains("s3cret"));
        let url = crate::items::db_url::SPEC
            .run(&state, json!({ "id": id }), &Env::fixed(Caller::Human))
            .map_or_default(|o| o.output["url"].clone());
        assert_eq!(
            url,
            json!("postgresql://app:s3cret@db.example.test:5432/shop?sslmode=require")
        );
        let again = apply(
            &mut state,
            &super::SPEC,
            json!({ "id": id, "url": "postgres://app:s3cret@db.example.test/shop?sslmode=require" }),
        );
        assert_eq!(again.map(|o| o["changed"].clone()), Some(json!([])));
    }

    #[test]
    fn agents_cannot_build_urls() {
        let mut state = State::default();
        let created = apply(&mut state, &super::SPEC, json!({ "url": "redis://cache.test" }));
        let id = created.map_or_default(|o| o["id"].as_str().unwrap_or_default().to_owned());
        let env = Env::fixed(Caller::Agent {
            name: "claude".into(),
        });
        let outcome = crate::items::db_url::SPEC.run(&state, json!({ "id": id }), &env);
        assert!(matches!(outcome, Err(crate::registry::OpError::Denied { .. })));
    }
}
