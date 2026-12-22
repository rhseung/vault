use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use crate::items::{layout, structured};
use crate::model::{Item, Secret, State};
use crate::registry::{Address, ApprovalRequest, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    #[serde(rename = "ref")]
    pub reference: String,
    // 셸 훅처럼 사람이 직접 부르지 않은 읽기. 다시 확인할 칸이면 승인 요청을 만들지 않고 ASKS_FIRST로 거절한다.
    #[serde(default)]
    pub no_prompt: bool,
}

pub const ASKS_FIRST: &str = "this field asks again before it is read";

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub value: Secret,
}

#[query(
    id = "ref.read",
    summary = "Read the value a vault:// reference points to",
    access = "reveal"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Output, OpError> {
    let address = Address::parse(&input.reference).map_err(|_| OpError::Input)?;
    if !env.approved && guarded(state, &address) {
        if input.no_prompt {
            return Err(OpError::Invalid(ASKS_FIRST.into()));
        }
        return Err(OpError::NeedsApproval(ApprovalRequest {
            op: "ref.read".into(),
            caller: env.caller.clone(),
        }));
    }
    Ok(Output {
        value: value(state, &address)?,
    })
}

// 값을 만드는 원본 칸이 "볼 때 다시 확인"이면 승인을 받는다. env 묶음 변수는 variables, DB 주소는 비밀번호가 원본이다.
// value()는 특수 주소를 라벨보다 먼저 풀므로, 라벨이 같은 다른 칸이 있어도 특수 주소의 원본을 함께 본다.
fn guarded(state: &State, address: &Address) -> bool {
    let reauth = |item: &Item, field: &str| item.fields.get(field).is_some_and(|f| f.reauth);
    let located = locate(state, address).is_ok_and(|(item, field)| reauth(item, &field));
    let (Some(name), Ok(Some(item))) = (&address.field, find_item(state, &address.item)) else {
        return located;
    };
    let special = match item.item_type.as_str() {
        "env-bundle" => !item.fields.contains_key(name.as_str()) && reauth(item, "variables"),
        "database" if name == "url" => reauth(item, "password") || reauth(item, "ssh-password"),
        _ => false,
    };
    located || special
}

// 필드에 그대로 있는 값 말고도, env 묶음의 변수(`KEY` 또는 `KEY@프로필`)와 DB 아이템의 `url`을 주소로 읽는다.
pub fn value(state: &State, address: &Address) -> Result<Secret, OpError> {
    let unresolved = || OpError::Unresolved(address.to_string());
    if let (Some(name), true) = (&address.field, address.vault.eq_ignore_ascii_case(state.vault()))
        && let Some(item) = find_item(state, &address.item)?
    {
        if item.item_type == "env-bundle" && !item.fields.contains_key(name.as_str()) {
            let (key, wanted) = name
                .split_once('@')
                .map_or((name.as_str(), None), |(k, p)| (k, Some(p)));
            let table = structured::env_table(item)?;
            let profile = structured::profile(item, wanted);
            if let Some(row) = table.row(key) {
                return row.value(&profile).cloned().ok_or_else(unresolved);
            }
        }
        if item.item_type == "database" && name == "url" {
            let db = structured::connection(item)?;
            return if db.engine().is_some() {
                Ok(db.url(true))
            } else {
                Err(unresolved())
            };
        }
    }
    let (item, field) = locate(state, address)?;
    item.fields
        .get(&field)
        .map(|f| f.value.clone())
        .ok_or_else(unresolved)
}

pub fn locate<'a>(state: &'a State, address: &Address) -> Result<(&'a Item, String), OpError> {
    let unresolved = || OpError::Unresolved(address.to_string());
    if !address.vault.eq_ignore_ascii_case(state.vault()) {
        return Err(unresolved());
    }
    let item = find_item(state, &address.item)?.ok_or_else(unresolved)?;
    let spec = layout::spec(item)?;
    let fields = layout::ordered(item, spec);
    let field = match &address.field {
        Some(name) => fields
            .iter()
            .find(|f| f.id == name)
            .or_else(|| fields.iter().find(|f| f.label.eq_ignore_ascii_case(name))),
        None => fields
            .iter()
            .find(|f| f.concealed && !f.field.value.expose().is_empty())
            .or_else(|| fields.first()),
    }
    .ok_or_else(unresolved)?;
    Ok((item, field.id.to_owned()))
}

// 참조는 ID를 먼저 보고, 없으면 제목을 대소문자 없이 본다. 같은 제목이 둘이면 조용히 하나를 고르지 않는다.
// 휴지통의 항목은 참조로 읽지 않는다.
pub fn find_item<'a>(state: &'a State, name: &str) -> Result<Option<&'a Item>, OpError> {
    let live = || state.items().filter(|i| i.trashed_ms.is_none());
    if let Some(item) = live().find(|i| i.id.0 == name) {
        return Ok(Some(item));
    }
    let mut matches = live().filter(|i| i.title.eq_ignore_ascii_case(name));
    let first = matches.next();
    if matches.next().is_some() {
        return Err(OpError::Ambiguous(name.to_owned()));
    }
    Ok(first)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::items::test_support::login;
    use crate::registry::{Caller, Env, OpError};

    fn read(reference: &str) -> Result<Value, OpError> {
        let (state, _) = login();
        super::SPEC
            .run(&state, json!({ "ref": reference }), &Env::fixed(Caller::Human))
            .map(|o| o.output)
    }

    #[test]
    fn reads_a_field_by_title_and_id() {
        assert_eq!(
            read("vault://personal/github/password").ok(),
            Some(json!({ "value": "hunter2" }))
        );
        assert_eq!(
            read("vault://personal/GitHub/username").ok(),
            Some(json!({ "value": "octo" }))
        );
    }

    #[test]
    fn defaults_to_the_concealed_field() {
        assert_eq!(
            read("vault://personal/GitHub").ok(),
            Some(json!({ "value": "hunter2" }))
        );
    }

    #[test]
    fn misses_are_errors() {
        assert!(matches!(
            read("vault://work/GitHub/password"),
            Err(OpError::Unresolved(_))
        ));
        assert!(matches!(
            read("vault://personal/GitHub/nope"),
            Err(OpError::Unresolved(_))
        ));
        assert!(matches!(read("not a ref"), Err(OpError::Input)));
    }

    #[test]
    fn reads_env_variables_and_database_urls() {
        use crate::items::test_support::{apply, bundle};
        use crate::model::State;

        let mut state = State::default();
        let id = bundle(&mut state);
        apply(
            &mut state,
            &crate::items::env_paste::SPEC,
            json!({ "id": id, "text": "API_TOKEN=dev-token\n" }),
        );
        apply(
            &mut state,
            &crate::items::env_paste::SPEC,
            json!({ "id": id, "text": "API_TOKEN=prod-token\n", "profile": "prod" }),
        );
        apply(
            &mut state,
            &crate::items::db_from_url::SPEC,
            json!({ "title": "orders", "url": "mysql://root:pw@localhost/orders" }),
        );
        let read = |reference: &str| {
            super::SPEC
                .run(&state, json!({ "ref": reference }), &Env::fixed(Caller::Human))
                .map(|o| o.output["value"].clone())
                .ok()
        };
        assert_eq!(read("vault://personal/shop/API_TOKEN"), Some(json!("dev-token")));
        assert_eq!(
            read("vault://personal/shop/API_TOKEN@prod"),
            Some(json!("prod-token"))
        );
        assert_eq!(read("vault://personal/shop/project"), Some(json!("shop")));
        assert_eq!(read("vault://personal/shop/MISSING"), None);
        assert_eq!(
            read("vault://personal/orders/url"),
            Some(json!("mysql://root:pw@localhost:3306/orders"))
        );
    }

    #[test]
    fn agents_cannot_read() {
        let (state, _) = login();
        let env = Env::fixed(Caller::Agent {
            name: "claude".into(),
        });
        let outcome = super::SPEC.run(&state, json!({ "ref": "vault://personal/GitHub" }), &env);
        assert!(matches!(outcome, Err(OpError::Denied { .. })));
    }
}
