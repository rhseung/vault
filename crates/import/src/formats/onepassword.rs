use std::collections::BTreeMap;
use std::io::{Cursor, Read};

use serde_json::Value;
use vault_core::import::draft::{CustomValue, Draft};
use vault_core::model::{Secret, engine_named};
use zeroize::Zeroizing;

use crate::convert::{self, Address};
use crate::{Format, ImportError, Parsed, Skipped, Source};

pub static FORMAT: Format = Format {
    id: "1pux",
    name: "1Password (1PUX)",
    guide: "1Password 데스크톱 앱 → 파일 → 내보내기 → 계정을 고르고 1PUX 형식으로 저장한다. 패스키까지 옮기려면 iPhone 1Password 앱의 설정 → 고급 → 내보내기(CXP)를 쓴다.",
    plaintext: true,
    detect,
    parse,
};

fn detect(source: &Source<'_>) -> bool {
    source.extension() == "1pux"
        || (source.bytes.starts_with(b"PK")
            && archive(source).is_ok_and(|mut a| a.by_name("export.data").is_ok()))
}

fn archive<'a>(source: &Source<'a>) -> Result<zip::ZipArchive<Cursor<&'a [u8]>>, ImportError> {
    zip::ZipArchive::new(Cursor::new(source.bytes)).map_err(|_| ImportError::NotThisFormat("1PUX"))
}

fn parse(source: &Source<'_>) -> Result<Parsed, ImportError> {
    let mut archive = archive(source)?;
    let data = {
        let mut entry = archive
            .by_name("export.data")
            .map_err(|_| ImportError::NotThisFormat("1PUX"))?;
        let mut text = Zeroizing::new(String::new());
        entry
            .read_to_string(&mut text)
            .map_err(|_| ImportError::Malformed("export.data is not readable text".into()))?;
        text
    };
    let export: Value =
        serde_json::from_str(&data).map_err(|_| ImportError::Malformed("export.data is not JSON".into()))?;
    let mut files: Files = BTreeMap::new();
    for index in 0..archive.len() {
        let Ok(mut entry) = archive.by_index(index) else {
            continue;
        };
        let Some(name) = entry
            .name()
            .ok()
            .and_then(|n| n.strip_prefix("files/").map(str::to_owned))
        else {
            continue;
        };
        let Some((id, file_name)) = name.split_once("__") else {
            continue;
        };
        let mut bytes = Zeroizing::new(Vec::new());
        if entry.read_to_end(&mut bytes).is_ok() {
            files.insert(id.to_owned(), (file_name.to_owned(), bytes));
        }
    }
    let vaults: Vec<&Value> = export
        .get("accounts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|a| a.get("vaults").and_then(Value::as_array))
        .flatten()
        .collect();
    let many_vaults = vaults.len() > 1;
    let mut parsed = Parsed::default();
    for vault in vaults {
        let vault_name = str_at(vault, "/attrs/name");
        for item in vault.get("items").and_then(Value::as_array).into_iter().flatten() {
            let mut draft = convert_item(item, &files, &mut parsed.skipped);
            if many_vaults && !vault_name.is_empty() {
                draft.tags.push(vault_name.to_owned());
            }
            parsed.items.push(draft);
        }
    }
    Ok(parsed)
}

fn str_at<'a>(value: &'a Value, pointer: &str) -> &'a str {
    value.pointer(pointer).and_then(Value::as_str).unwrap_or_default()
}

struct Category {
    uuid: &'static str,
    to: &'static str,
    name: &'static str,
    fields: &'static [(&'static str, &'static str)],
}

const OTHER: Category = Category {
    uuid: "",
    to: "blank",
    name: "Other",
    fields: &[],
};

// 1Password 카테고리 → Vault 타입과 필드. 자리가 없는 필드와 대응 타입이 없는 카테고리는 사용자 정의 필드가 된다.
static CATEGORIES: &[Category] = &[
    Category {
        uuid: "001",
        to: "login",
        name: "Login",
        fields: &[],
    },
    Category {
        uuid: "002",
        to: "card",
        name: "Credit Card",
        fields: &[
            ("cardholder", "holder"),
            ("ccnum", "number"),
            ("cvv", "code"),
            ("expiry", "expiry"),
            ("bank", "issuer"),
            ("pin", "pin"),
        ],
    },
    Category {
        uuid: "003",
        to: "secure-note",
        name: "Secure Note",
        fields: &[],
    },
    Category {
        uuid: "004",
        to: "identity",
        name: "Identity",
        fields: &[
            ("birthdate", "birthday"),
            ("cellphone", "phone"),
            ("defphone", "phone"),
            ("email", "email"),
            ("address", "address"),
        ],
    },
    Category {
        uuid: "005",
        to: "login",
        name: "Password",
        fields: &[("password", "password")],
    },
    Category {
        uuid: "006",
        to: "secure-note",
        name: "Document",
        fields: &[],
    },
    Category {
        uuid: "100",
        to: "software-license",
        name: "Software License",
        fields: &[
            ("reg_code", "key"),
            ("reg_email", "email"),
            ("order_date", "purchase-date"),
        ],
    },
    Category {
        uuid: "101",
        to: "bank-account",
        name: "Bank Account",
        fields: &[
            ("bankName", "bank"),
            ("accountNo", "number"),
            ("owner", "holder"),
            ("telephonePin", "password"),
        ],
    },
    Category {
        uuid: "102",
        to: "database",
        name: "Database",
        fields: &[
            ("database_type", "engine"),
            ("hostname", "host"),
            ("port", "port"),
            ("database", "database"),
            ("username", "user"),
            ("password", "password"),
        ],
    },
    Category {
        uuid: "103",
        to: "drivers-license",
        name: "Driver License",
        fields: &[
            ("fullname", "name"),
            ("birthdate", "birthday"),
            ("number", "number"),
            ("class", "class"),
            ("expiry_date", "renewal-date"),
            ("state", "issuer"),
        ],
    },
    Category {
        uuid: "106",
        to: "passport",
        name: "Passport",
        fields: &[
            ("number", "number"),
            ("fullname", "name-latin"),
            ("nationality", "nationality"),
            ("issuing_country", "issuing-country"),
            ("birthdate", "birthday"),
            ("sex", "sex"),
            ("issue_date", "issue-date"),
            ("expiry_date", "expiry-date"),
            ("issuing_authority", "issuer"),
        ],
    },
    Category {
        uuid: "109",
        to: "wifi",
        name: "Wireless Router",
        fields: &[
            ("network_name", "ssid"),
            ("wireless_password", "password"),
            ("wireless_security", "security"),
        ],
    },
    Category {
        uuid: "110",
        to: "login",
        name: "Server",
        fields: &[
            ("url", "website"),
            ("username", "username"),
            ("password", "password"),
        ],
    },
    Category {
        uuid: "112",
        to: "api-token",
        name: "API Credential",
        fields: &[
            ("credential", "token"),
            ("hostname", "url"),
            ("expires", "expiry-date"),
            ("type", "service"),
        ],
    },
    Category {
        uuid: "114",
        to: "ssh-key",
        name: "SSH Key",
        fields: &[("private_key", "private-key")],
    },
    Category {
        uuid: "104",
        to: "blank",
        name: "Outdoor License",
        fields: &[],
    },
    Category {
        uuid: "105",
        to: "blank",
        name: "Membership",
        fields: &[],
    },
    Category {
        uuid: "107",
        to: "blank",
        name: "Reward Program",
        fields: &[],
    },
    Category {
        uuid: "108",
        to: "blank",
        name: "Social Security Number",
        fields: &[],
    },
    Category {
        uuid: "111",
        to: "blank",
        name: "Email Account",
        fields: &[],
    },
    Category {
        uuid: "113",
        to: "blank",
        name: "Medical Record",
        fields: &[],
    },
    Category {
        uuid: "115",
        to: "blank",
        name: "Crypto Wallet",
        fields: &[],
    },
];

fn category(uuid: &str) -> &'static Category {
    CATEGORIES.iter().find(|c| c.uuid == uuid).unwrap_or(&OTHER)
}

type Files = BTreeMap<String, (String, Zeroizing<Vec<u8>>)>;

fn array<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value.get(key).and_then(Value::as_array).into_iter().flatten()
}

fn convert_item(item: &Value, files: &Files, skipped: &mut Vec<Skipped>) -> Draft {
    let category = category(
        item.get("categoryUuid")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    );
    let mut draft = overview(item, category);
    let details = item.get("details").cloned().unwrap_or(Value::Null);
    for field in array(&details, "loginFields") {
        let value = field.get("value").and_then(Value::as_str).unwrap_or_default();
        match field.get("designation").and_then(Value::as_str) {
            Some("username") if !draft.fields.contains_key("username") => draft.set("username", value),
            Some("password") if !draft.fields.contains_key("password") => draft.set("password", value),
            _ => {
                let label = field.get("name").and_then(Value::as_str).unwrap_or("field");
                let concealed = field.get("fieldType").and_then(Value::as_str) == Some("P");
                draft.add(label, value, concealed);
            }
        }
    }
    let notes = details
        .get("notesPlain")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if category.to == "blank" {
        draft.add("Notes", notes, false);
    } else {
        draft.set("notes", notes);
    }
    let mut names = (String::new(), String::new());
    for section in array(&details, "sections") {
        let section_title = section.get("title").and_then(Value::as_str).unwrap_or_default();
        for field in array(section, "fields") {
            let id = field.get("id").and_then(Value::as_str).unwrap_or_default();
            let value = field.get("value").cloned().unwrap_or(Value::Null);
            match (category.to, id) {
                ("identity", "firstname") => names.0 = scalar(&value).0,
                ("identity", "lastname") => names.1 = scalar(&value).0,
                _ => {}
            }
            section_field(&mut draft, category, field, section_title, files, skipped);
        }
    }
    if category.to == "identity" && !draft.fields.contains_key("name") {
        draft.set("name", &convert::name(&names.0, &names.1));
    }
    if let Some(document) = details.get("documentAttributes") {
        attach(&mut draft, "Document", document, files, skipped);
    }
    for (index, old) in array(&details, "passwordHistory").enumerate() {
        let value = old.get("value").and_then(Value::as_str).unwrap_or_default();
        if !value.is_empty() {
            draft.custom.push(custom(
                &format!("Previous password {}", index + 1),
                value,
                None,
                true,
                "Password history",
            ));
        }
    }
    draft
}

fn overview(item: &Value, category: &Category) -> Draft {
    let mut draft = Draft::login(str_at(item, "/overview/title"));
    draft.item_type = category.to.into();
    draft.source_type = Some(category.name.into());
    draft.modified_ms = item.get("updatedAt").and_then(Value::as_u64).map(|s| s * 1000);
    let overview = item.get("overview").cloned().unwrap_or(Value::Null);
    draft.tags = array(&overview, "tags")
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    if item.get("state").and_then(Value::as_str) == Some("archived") {
        draft.tags.push("archived".into());
    }
    draft.urls = array(&overview, "urls")
        .filter_map(|u| u.get("url").and_then(Value::as_str))
        .map(str::to_owned)
        .collect();
    let url = str_at(item, "/overview/url");
    if !url.is_empty() && !draft.urls.iter().any(|u| u == url) {
        draft.urls.insert(0, url.to_owned());
    }
    draft
}

fn section_field(
    draft: &mut Draft,
    category: &Category,
    field: &Value,
    section: &str,
    files: &Files,
    skipped: &mut Vec<Skipped>,
) {
    let id = field.get("id").and_then(Value::as_str).unwrap_or_default();
    let title = field
        .get("title")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
        .unwrap_or(id);
    let value = field.get("value").cloned().unwrap_or(Value::Null);
    if let Some(file) = value.get("file") {
        attach(draft, title, file, files, skipped);
        return;
    }
    if let Some(key) = value.get("sshKey") {
        draft.set(
            "private-key",
            key.get("privateKey").and_then(Value::as_str).unwrap_or_default(),
        );
        draft.set("public-key", str_at(key, "/metadata/publicKey"));
        draft.set("fingerprint", str_at(key, "/metadata/fingerprint"));
        draft.set("key-type", str_at(key, "/metadata/keyType"));
        return;
    }
    if let Some(address) = value.get("address") {
        let text = |k: &str| address.get(k).and_then(Value::as_str).unwrap_or_default();
        let converted = convert::address(&Address {
            street: text("street"),
            city: text("city"),
            region: text("state"),
            postal_code: text("zip"),
            country: text("country"),
        });
        if category.to == "identity" && !draft.fields.contains_key("address") {
            draft.set("address", &converted);
        } else {
            draft
                .custom
                .push(custom(title, &converted, Some("address"), false, section));
        }
        return;
    }
    let (text, kind, concealed) = scalar(&value);
    if text.is_empty() {
        return;
    }
    if kind == Some("totp") && category.to == "login" && !draft.fields.contains_key("otp") {
        let uri = totp_uri(&text, &draft.title);
        draft.set("otp", &uri);
        return;
    }
    let target = category
        .fields
        .iter()
        .find(|(from, _)| *from == id)
        .map(|(_, to)| *to);
    match target {
        Some(to) if !draft.fields.contains_key(to) => {
            let text = match to {
                "name" => convert::full_name(&text),
                "engine" => engine_named(&text).map_or(text.to_ascii_lowercase(), |e| e.id.to_owned()),
                _ => text,
            };
            draft.set(to, &text);
        }
        _ => draft.custom.push(custom(title, &text, kind, concealed, section)),
    }
}

fn custom(label: &str, value: &str, kind: Option<&str>, concealed: bool, section: &str) -> CustomValue {
    CustomValue {
        label: label.to_owned(),
        value: Secret::new(value),
        kind: kind.map(str::to_owned),
        concealed,
        section: (!section.trim().is_empty()).then(|| section.trim().to_owned()),
    }
}

fn attach(draft: &mut Draft, label: &str, file: &Value, files: &Files, skipped: &mut Vec<Skipped>) {
    let id = file.get("documentId").and_then(Value::as_str).unwrap_or_default();
    let name = file.get("fileName").and_then(Value::as_str).unwrap_or(label);
    let Some((stored_name, bytes)) = files.get(id) else {
        skipped.push(Skipped {
            title: format!("{} / {name}", draft.title),
            reason: "the attachment is missing from the export".into(),
        });
        return;
    };
    match convert::file(stored_name, bytes) {
        Some(value) => draft.custom.push(custom(name, &value, Some("file"), false, "")),
        None => skipped.push(Skipped {
            title: format!("{} / {name}", draft.title),
            reason: format!(
                "the attachment is larger than {} KB",
                convert::MAX_INLINE_FILE / 1024
            ),
        }),
    }
}

// 1PUX 필드 값은 {"종류": 값} 꼴이다. 종류로 Vault 필드 종류와 숨김 여부를 고른다.
fn scalar(value: &Value) -> (String, Option<&'static str>, bool) {
    let Some((kind, inner)) = value.as_object().and_then(|o| o.iter().next()) else {
        return (String::new(), None, false);
    };
    let text = match inner {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Object(o) => o
            .get("email_address")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        _ => String::new(),
    };
    match kind.as_str() {
        "concealed" => (text, Some("concealed"), true),
        "creditCardNumber" => (text, Some("card-number"), true),
        "totp" => (text, Some("totp"), true),
        "email" => (text, Some("email"), false),
        "phone" => (text, Some("phone"), false),
        "url" => (text, Some("url"), false),
        "date" => (inner.as_i64().map_or_default(convert::date), Some("date"), false),
        "monthYear" => (
            inner.as_i64().map_or_default(convert::month_year),
            Some("month-year"),
            false,
        ),
        _ => (text, None, false),
    }
}

fn totp_uri(secret: &str, title: &str) -> String {
    if secret.starts_with("otpauth://") {
        secret.to_owned()
    } else {
        format!(
            "otpauth://totp/{}?secret={}",
            title.replace(['/', '?', '&', '#', ' '], "_"),
            secret.replace(' ', "")
        )
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use serde_json::json;
    use zip::write::SimpleFileOptions;

    use crate::Source;

    fn export() -> Vec<u8> {
        let data = json!({ "accounts": [{ "attrs": { "name": "me" }, "vaults": [
            { "attrs": { "name": "Personal" }, "items": [
                { "uuid": "a", "categoryUuid": "001", "updatedAt": 1_700_000_000, "state": "active",
                  "overview": { "title": "GitHub", "url": "https://github.com", "urls": [{ "url": "https://gist.github.com" }], "tags": ["dev"] },
                  "details": { "notesPlain": "work account",
                    "loginFields": [
                        { "designation": "username", "value": "octo", "fieldType": "T", "name": "login" },
                        { "designation": "password", "value": "gh-pw", "fieldType": "P", "name": "password" }],
                    "sections": [{ "title": "Security", "fields": [
                        { "id": "otp", "title": "one-time password", "value": { "totp": "JBSWY3DPEHPK3PXP" } },
                        { "id": "q", "title": "Security question", "value": { "concealed": "blue" } }]}],
                    "passwordHistory": [{ "value": "old-pw", "time": 1 }] } },
                { "uuid": "b", "categoryUuid": "002", "overview": { "title": "Visa" },
                  "details": { "sections": [{ "fields": [
                      { "id": "cardholder", "value": { "string": "Hyunseung Ryu" } },
                      { "id": "ccnum", "value": { "creditCardNumber": "4111111111111111" } },
                      { "id": "expiry", "value": { "monthYear": 202_703 } },
                      { "id": "type", "title": "type", "value": { "creditCardType": "visa" } }]}] } },
                { "uuid": "c", "categoryUuid": "004", "overview": { "title": "Me" },
                  "details": { "sections": [{ "fields": [
                      { "id": "firstname", "value": { "string": "현승" } },
                      { "id": "lastname", "value": { "string": "류" } },
                      { "id": "birthdate", "value": { "date": 1_140_739_200 } },
                      { "id": "address", "title": "address", "value": { "address": { "street": "광주광역시 북구 첨단과기로 123", "zip": "61005", "country": "kr" } } }]}] } },
                { "uuid": "d", "categoryUuid": "006", "overview": { "title": "Scan" },
                  "details": { "documentAttributes": { "fileName": "scan.pdf", "documentId": "doc1" } } },
                { "uuid": "e", "categoryUuid": "105", "state": "archived", "overview": { "title": "Gym" },
                  "details": { "notesPlain": "member 42" } }
            ]},
            { "attrs": { "name": "Work" }, "items": [] }
        ]}]});
        let mut buffer = Cursor::new(Vec::new());
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = SimpleFileOptions::default();
        let _ = writer.start_file("export.data", options);
        let _ = writer.write_all(data.to_string().as_bytes());
        let _ = writer.start_file("files/doc1__scan.pdf", options);
        let _ = writer.write_all(b"%PDF-1.4 fake");
        let _ = writer.finish();
        buffer.into_inner()
    }

    #[test]
    fn maps_1password_items() {
        let bytes = export();
        let source = Source {
            name: "export.1pux",
            bytes: &bytes,
            password: None,
        };
        assert!((super::FORMAT.detect)(&source));
        let parsed = (super::FORMAT.parse)(&source).unwrap_or_default();
        let field = |i: usize, id: &str| {
            parsed.items[i]
                .fields
                .get(id)
                .map_or_default(|v| v.expose().to_owned())
        };
        assert_eq!(parsed.items.len(), 5);

        let login = &parsed.items[0];
        assert_eq!(login.item_type, "login");
        assert_eq!(field(0, "username"), "octo");
        assert_eq!(field(0, "password"), "gh-pw");
        assert!(field(0, "otp").starts_with("otpauth://totp/GitHub?secret=JBSWY3DPEHPK3PXP"));
        assert_eq!(login.urls, ["https://github.com", "https://gist.github.com"]);
        assert_eq!(login.tags, ["dev", "Personal"]);
        assert_eq!(login.modified_ms, Some(1_700_000_000_000));
        let question = login.custom.iter().find(|c| c.label == "Security question");
        assert!(question.is_some_and(|c| c.concealed && c.section.as_deref() == Some("Security")));
        assert!(
            login
                .custom
                .iter()
                .any(|c| c.value.expose() == "old-pw" && c.concealed)
        );

        assert_eq!(parsed.items[1].item_type, "card");
        assert_eq!(field(1, "number"), "4111111111111111");
        assert_eq!(field(1, "expiry"), "2027-03");
        assert!(field(1, "holder").contains("Hyunseung"));

        assert_eq!(parsed.items[2].item_type, "identity");
        assert!(field(2, "name").contains("\"family\":\"류\""));
        assert_eq!(field(2, "birthday"), "2006-02-24");
        assert!(field(2, "address").contains("첨단과기로"));

        assert!(
            parsed.items[3]
                .custom
                .iter()
                .any(|c| c.kind.as_deref() == Some("file") && c.value.expose().contains("scan.pdf"))
        );
        assert_eq!(parsed.items[4].item_type, "blank");
        assert_eq!(parsed.items[4].source_type.as_deref(), Some("Membership"));
        assert!(parsed.items[4].tags.contains(&"archived".to_owned()));
        assert_eq!(parsed.skipped, []);

        let env = vault_core::registry::Env::fixed(vault_core::registry::Caller::Human);
        let mut n = 0;
        for draft in &parsed.items {
            let item = vault_core::import::draft::to_item(
                draft,
                vault_core::model::ItemId("x".into()),
                &env,
                &mut || {
                    n += 1;
                    n.to_string()
                },
            );
            assert!(item.is_ok(), "{} did not convert", draft.title);
        }
    }
}
