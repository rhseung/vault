use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use crate::items::structured::text;
use crate::model::{Item, State};
use crate::registry::{Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub csv: String,
    pub count: usize,
}

const HEADER: [&str; 6] = ["title", "url", "username", "password", "otp", "notes"];

// 로그인만 내보낸다. 패스키와 다른 타입은 평문 파일에 넣지 않고 CXP로만 옮긴다(product.md 7절).
#[query(
    id = "export.csv",
    summary = "Export logins as a plaintext CSV for other password managers",
    access = "reveal"
)]
pub fn run(state: &State, _input: Input, _env: &Env) -> Result<Output, OpError> {
    let mut logins: Vec<&Item> = state
        .items()
        .filter(|item| item.item_type == "login" && item.trashed_ms.is_none())
        .collect();
    logins.sort_by_key(|item| item.title.to_lowercase());
    let mut csv = String::new();
    push_row(&mut csv, HEADER);
    for item in &logins {
        let url = text(item, "website").lines().next().unwrap_or("");
        push_row(
            &mut csv,
            [
                item.title.as_str(),
                url,
                text(item, "username"),
                text(item, "password"),
                text(item, "otp"),
                text(item, "notes"),
            ],
        );
    }
    Ok(Output {
        csv,
        count: logins.len(),
    })
}

fn push_row<const N: usize>(out: &mut String, cells: [&str; N]) {
    for (n, cell) in cells.iter().enumerate() {
        if n > 0 {
            out.push(',');
        }
        if cell.contains([',', '"', '\n', '\r']) {
            out.push('"');
            out.push_str(&cell.replace('"', "\"\""));
            out.push('"');
        } else {
            out.push_str(cell);
        }
    }
    out.push_str("\r\n");
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::{apply, login};
    use crate::registry::{Caller, Env};

    #[test]
    fn exports_logins_and_quotes_cells() {
        let (mut state, id) = login();
        apply(
            &mut state,
            &crate::items::edit::SPEC,
            json!({ "id": id, "fields": { "notes": "line one, \"two\"\nthree" } }),
        );
        let out = super::SPEC
            .run(&state, json!({}), &Env::fixed(Caller::Human))
            .map_or_default(|o| o.output);
        assert_eq!(out["count"], json!(1));
        let csv = out["csv"].as_str().unwrap_or_default();
        assert!(csv.starts_with("title,url,username,password,otp,notes\r\n"));
        assert!(csv.contains("\"line one, \"\"two\"\"\nthree\""));

        apply(&mut state, &crate::items::trash::SPEC, json!({ "id": id }));
        let empty = super::SPEC
            .run(&state, json!({}), &Env::fixed(Caller::Human))
            .map(|o| o.output["count"].clone());
        assert_eq!(empty.ok(), Some(json!(0)));
    }
}
