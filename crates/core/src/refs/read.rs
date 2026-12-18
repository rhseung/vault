use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use crate::items::layout;
use crate::model::{Item, Secret, State};
use crate::registry::{Address, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    #[serde(rename = "ref")]
    pub reference: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub value: Secret,
}

#[query(
    id = "ref.read",
    summary = "Read the value a vault:// reference points to",
    access = "reveal"
)]
pub fn run(state: &State, input: Input, _env: &Env) -> Result<Output, OpError> {
    let address = Address::parse(&input.reference).map_err(|_| OpError::Input)?;
    let (item, field) = locate(state, &address)?;
    let field = item
        .fields
        .get(&field)
        .ok_or_else(|| OpError::Unresolved(address.to_string()))?;
    Ok(Output {
        value: field.value.clone(),
    })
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
fn find_item<'a>(state: &'a State, name: &str) -> Result<Option<&'a Item>, OpError> {
    if let Some(item) = state.items().find(|i| i.id.0 == name) {
        return Ok(Some(item));
    }
    let mut matches = state.items().filter(|i| i.title.eq_ignore_ascii_case(name));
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
    fn agents_cannot_read() {
        let (state, _) = login();
        let env = Env::fixed(Caller::Agent {
            name: "claude".into(),
        });
        let outcome = super::SPEC.run(&state, json!({ "ref": "vault://personal/GitHub" }), &env);
        assert!(matches!(outcome, Err(OpError::Denied { .. })));
    }
}
