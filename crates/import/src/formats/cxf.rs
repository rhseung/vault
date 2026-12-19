use serde_json::Value;
use vault_core::import::draft::Draft;
use vault_core::items::cxf;
use vault_core::model::ItemId;

use crate::{Format, ImportError, Parsed, Skipped, Source};

pub static FORMAT: Format = Format {
    id: "cxf",
    name: "CXF",
    guide: "FIDO 자격 증명 교환 형식(CXF) JSON 파일. 다른 관리자가 CXF 파일로 내보냈을 때 쓴다. 앱끼리 바로 옮기는 CXP는 맥과 iPhone 앱에서 고른다.",
    plaintext: true,
    detect,
    parse,
};

fn json(source: &Source<'_>) -> Option<Value> {
    serde_json::from_str(source.text()?).ok()
}

fn detect(source: &Source<'_>) -> bool {
    json(source).is_some_and(|v| v.get("exporterRpId").is_some() && v.get("accounts").is_some())
}

fn parse(source: &Source<'_>) -> Result<Parsed, ImportError> {
    let value = json(source).ok_or(ImportError::NotThisFormat("CXF"))?;
    let mut parsed = Parsed::default();
    let items = value
        .get("accounts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|account| account.get("items").and_then(Value::as_array))
        .flatten();
    for item in items {
        let title = item
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        match cxf::import(item, ItemId(String::new()), 0) {
            Ok(imported) => {
                let mut draft = Draft::from_item(&imported.item);
                for leftover in imported.leftovers {
                    draft.add(&leftover.label, leftover.value.expose(), true);
                }
                draft.tags = strings(item.get("tags"));
                draft.modified_ms = item.get("modifiedAt").and_then(Value::as_u64).map(|s| s * 1000);
                parsed.items.push(draft);
            }
            Err(error) => parsed.skipped.push(Skipped {
                title,
                reason: error.to_string(),
            }),
        }
    }
    Ok(parsed)
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::Source;

    #[test]
    fn reads_a_cxf_file() {
        let text = r#"{"version":{"major":1,"minor":0},"exporterRpId":"example.test","exporterDisplayName":"Example","timestamp":1,
            "accounts":[{"id":"a","username":"","email":"me@example.test","items":[
              {"id":"i1","title":"GitHub","modifiedAt":1700000000,"tags":["dev"],"scope":{"urls":["https://github.com"]},
               "credentials":[{"type":"basic-auth","username":{"fieldType":"string","value":"octo"},"password":{"fieldType":"concealed-string","value":"pw"}}]},
              {"id":"i2","title":"Broken"}]}]}"#;
        let source = Source {
            name: "export.json",
            bytes: text.as_bytes(),
            password: None,
        };
        assert!((super::FORMAT.detect)(&source));
        let parsed = (super::FORMAT.parse)(&source).unwrap_or_default();
        assert_eq!(parsed.items.len(), 1);
        let draft = &parsed.items[0];
        assert_eq!(draft.item_type, "login");
        assert_eq!(
            draft
                .fields
                .get("username")
                .map(vault_core::model::Secret::expose),
            Some("octo")
        );
        assert_eq!(draft.tags, ["dev"]);
        assert_eq!(parsed.skipped.len(), 1);
    }
}
