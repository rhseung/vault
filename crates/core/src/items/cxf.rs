use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use serde_json::{Map, Value, json};

use super::layout;
use crate::model::{Field, Item, ItemId, PersonName, PostalAddress, Script, Secret};
use crate::registry::{self, FieldKind, FieldSpec, ItemTypeSpec};

const EXTENSION: &str = "vault";
const URLS: &str = "scope.urls";
const PEM_BEGIN: &str = "-----BEGIN PRIVATE KEY-----";
const PEM_END: &str = "-----END PRIVATE KEY-----";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CxfError {
    #[error("unknown item type `{0}`")]
    UnknownItemType(String),
    #[error("CXF item is malformed")]
    Malformed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leftover {
    pub label: String,
    pub value: Secret,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    pub item: Item,
    // 템플릿에 자리가 없는 값. 가져오기 화면이 사용자 정의 필드로 붙인다.
    pub leftovers: Vec<Leftover>,
    // 웹사이트 칸이 이미 찬 뒤의 주소. 가져오기가 URL 종류의 칸으로 더한다.
    pub urls: Vec<String>,
}

// 내보낸 값은 평문 JSON이다. 이 값은 내보내기 파일이나 CXP로만 흘려보낸다.
pub fn export(item: &Item) -> Result<Value, CxfError> {
    let spec = registry::item_type(&item.item_type)
        .ok_or_else(|| CxfError::UnknownItemType(item.item_type.clone()))?;
    let mut credentials: BTreeMap<&str, Map<String, Value>> = BTreeMap::new();
    let mut custom = Vec::new();
    let mut urls = Vec::new();

    for field in layout::ordered(item, spec) {
        let value = field.field.value.expose();
        let exported = if field.template.is_none() && field.kind == FieldKind::Url {
            urls.push(value.to_owned());
            true
        } else {
            field
                .template
                .is_some_and(|template| export_field(template, value, &mut credentials, &mut urls))
        };
        if !exported {
            custom.push(json!({ "id": field.id, "fieldType": field.kind.cxf_field_type(), "value": value, "label": field.label }));
        }
    }

    // CXF의 ssh-key는 keyType과 privateKey가 모두 있어야 한다. 하나라도 없으면 사용자 정의 필드로 돌린다.
    if let Some(ssh) = credentials.get("ssh-key")
        && !(ssh.contains_key("keyType") && ssh.contains_key("privateKey"))
        && let Some(ssh) = credentials.remove("ssh-key")
    {
        for (member, value) in ssh {
            custom.push(json!({ "fieldType": "string", "value": value, "label": member }));
        }
    }

    let mut list: Vec<Value> = spec
        .cxf
        .iter()
        .filter_map(|kind| {
            let mut credential = credentials.remove(kind)?;
            credential.insert("type".into(), Value::String((*kind).into()));
            Some(Value::Object(credential))
        })
        .collect();
    if !custom.is_empty() {
        list.push(json!({ "type": "custom-fields", "fields": custom }));
    }

    // CXF에 영문 이름, 지번, 참고항목 자리가 없다. Vault끼리는 확장에 원래 값을 실어 그대로 돌아오게 한다.
    let structured: Map<String, Value> = item
        .fields
        .iter()
        .filter(|(id, _)| {
            spec.field(id)
                .is_some_and(|f| matches!(f.kind, FieldKind::Name | FieldKind::Address))
        })
        .map(|(id, f)| (id.clone(), Value::String(f.value.expose().to_owned())))
        .collect();
    let mut extension = json!({ "name": EXTENSION, "itemType": item.item_type });
    if !structured.is_empty() {
        extension["values"] = Value::Object(structured);
    }
    let mut out = json!({
        "id": URL_SAFE_NO_PAD.encode(item.id.0.as_bytes()),
        "title": item.title,
        "modifiedAt": item.updated_ms / 1000,
        "credentials": list,
        "extensions": [extension],
    });
    if !urls.is_empty() {
        out["scope"] = json!({ "urls": urls, "androidApps": [] });
    }
    Ok(out)
}

fn export_field(
    field: &FieldSpec,
    value: &str,
    credentials: &mut BTreeMap<&'static str, Map<String, Value>>,
    urls: &mut Vec<String>,
) -> bool {
    let Some(target): Option<&'static str> = field.cxf else {
        return false;
    };
    if target == URLS {
        urls.push(value.to_owned());
        return true;
    }
    let (credential, member) = target.split_once('.').unwrap_or((target, ""));
    let entry = match (credential, member) {
        ("totp", "") => {
            let Some(totp) = otpauth::parse(value) else {
                return false;
            };
            credentials.insert("totp", totp);
            return true;
        }
        ("passkey", "") => {
            let Ok(Value::Object(passkey)) = serde_json::from_str::<Value>(value) else {
                return false;
            };
            credentials.insert("passkey", passkey);
            return true;
        }
        ("person-name", "") => {
            let Some(name) = PersonName::parse(value) else {
                return false;
            };
            let entry = credentials.entry("person-name").or_default();
            for (member, text) in [
                ("given", name.given(Script::Hangul)),
                ("surname", name.family(Script::Hangul)),
            ] {
                if !text.is_empty() {
                    entry.insert(member.into(), json!({ "fieldType": "string", "value": text }));
                }
            }
            return true;
        }
        ("address", "") => {
            let Some(address) = PostalAddress::parse(value) else {
                return false;
            };
            let parts = address.parts(Script::Hangul);
            let street = if address.is_korean() {
                address.street(Script::Hangul)
            } else {
                [parts.line1, parts.line2]
                    .into_iter()
                    .filter(|l| !l.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            let entry = credentials.entry("address").or_default();
            for (member, field_type, text) in [
                ("streetAddress", "string", street.as_str()),
                ("postalCode", "string", address.postal_code.as_str()),
                ("city", "string", parts.city),
                ("territory", "subdivision-code", parts.region),
                ("country", "country-code", address.country.as_str()),
            ] {
                if !text.is_empty() {
                    entry.insert(member.into(), json!({ "fieldType": field_type, "value": text }));
                }
            }
            return true;
        }
        ("ssh-key", "privateKey") => match pem_to_der(value) {
            Some(der) => Value::String(URL_SAFE_NO_PAD.encode(der)),
            None => return false,
        },
        ("ssh-key", "keyType" | "keyComment") => Value::String(value.to_owned()),
        ("wifi", "networkSecurityType") => {
            json!({ "fieldType": "wifi-network-security-type", "value": value })
        }
        _ => json!({ "fieldType": field.kind.cxf_field_type(), "value": value }),
    };
    credentials
        .entry(credential)
        .or_default()
        .insert(member.to_owned(), entry);
    true
}

pub fn import(cxf: &Value, id: ItemId, now_ms: u64) -> Result<Imported, CxfError> {
    let credentials = cxf
        .get("credentials")
        .and_then(Value::as_array)
        .ok_or(CxfError::Malformed)?;
    let title = cxf
        .get("title")
        .and_then(Value::as_str)
        .ok_or(CxfError::Malformed)?;
    let spec = pick_type(cxf, credentials).ok_or(CxfError::Malformed)?;
    let mut imported = Imported {
        item: Item::new(id, spec.id, title, now_ms),
        leftovers: Vec::new(),
        urls: Vec::new(),
    };

    let urls = cxf
        .pointer("/scope/urls")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    let website = find(spec, |f| f.cxf == Some(URLS));
    for url in urls.filter_map(Value::as_str) {
        match website {
            Some(field) if imported.item.fields.contains_key(field.id) => imported.urls.push(url.to_owned()),
            _ => imported.place(spec, website, "URL", url),
        }
    }

    for credential in credentials {
        let Some(kind) = credential.get("type").and_then(Value::as_str) else {
            return Err(CxfError::Malformed);
        };
        match kind {
            "totp" => {
                let uri = otpauth::build(credential).ok_or(CxfError::Malformed)?;
                imported.place(spec, find(spec, |f| f.cxf == Some("totp")), "TOTP", &uri);
            }
            "person-name" => {
                let name = name_from(credential);
                imported.place(spec, find(spec, |f| f.cxf == Some("person-name")), "name", &name);
            }
            "address" => imported.place_address(spec, credential),
            "passkey" => {
                let mut passkey = credential.as_object().cloned().unwrap_or_default();
                passkey.remove("type");
                let json = Value::Object(passkey).to_string();
                imported.place(spec, find(spec, |f| f.cxf == Some("passkey")), "passkey", &json);
            }
            "custom-fields" => {
                for field in credential
                    .get("fields")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let label = field.get("label").and_then(Value::as_str).unwrap_or_default();
                    let id = field.get("id").and_then(Value::as_str).unwrap_or_default();
                    let target = find(spec, |f| f.id == id)
                        .or_else(|| find(spec, |f| f.label.ko == label || f.label.en == label));
                    imported.place(
                        spec,
                        target,
                        if label.is_empty() { id } else { label },
                        &scalar(field.get("value")),
                    );
                }
            }
            _ => {
                let Some(members) = credential.as_object() else {
                    return Err(CxfError::Malformed);
                };
                for (member, value) in members
                    .iter()
                    .filter(|(m, _)| !matches!(m.as_str(), "type" | "id" | "extensions"))
                {
                    let target = format!("{kind}.{member}");
                    let text = match target.as_str() {
                        "ssh-key.privateKey" => {
                            der_to_pem(value.as_str().unwrap_or_default()).ok_or(CxfError::Malformed)?
                        }
                        _ if value.is_object() => scalar(value.get("value")),
                        _ => scalar(Some(value)),
                    };
                    imported.place(
                        spec,
                        find(spec, |f| f.cxf == Some(target.as_str())),
                        member,
                        &text,
                    );
                }
            }
        }
    }
    restore_values(cxf, spec, &mut imported.item);
    layout::materialize(&mut imported.item, spec);
    Ok(imported)
}

impl Imported {
    fn place_address(&mut self, spec: &ItemTypeSpec, credential: &Value) {
        let address = address_from(credential);
        self.place(
            spec,
            find(spec, |f| f.cxf == Some("address")),
            "address",
            &address,
        );
        let tel = member(credential, "tel");
        if !tel.is_empty() {
            self.place(spec, find(spec, |f| f.cxf == Some("address.tel")), "tel", &tel);
        }
    }

    fn place(&mut self, spec: &ItemTypeSpec, field: Option<&FieldSpec>, label: &str, value: &str) {
        match field {
            Some(field) if !self.item.fields.contains_key(field.id) => {
                self.item.fields.insert(field.id.into(), Field::new(value));
            }
            _ => self.leftovers.push(Leftover {
                label: if label.is_empty() {
                    spec.name.ko.into()
                } else {
                    label.into()
                },
                value: Secret::new(value),
            }),
        }
    }
}

fn find(spec: &ItemTypeSpec, matches: impl Fn(&FieldSpec) -> bool) -> Option<&'static FieldSpec> {
    spec.fields.iter().find(|f| matches(f))
}

// Vault가 내보낸 항목은 확장에 실린 원래 값(영문 이름, 지번 등)으로 CXF 표준 자리에서 읽은 값을 덮는다.
fn restore_values(cxf: &Value, spec: &ItemTypeSpec, item: &mut Item) {
    let values = cxf
        .get("extensions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|e| e.get("name").and_then(Value::as_str) == Some(EXTENSION))
        .filter_map(|e| e.get("values").and_then(Value::as_object))
        .flatten();
    for (id, value) in values {
        if let (Some(field), Some(text)) = (spec.field(id), value.as_str()) {
            item.fields.insert(field.id.into(), Field::new(text));
        }
    }
}

fn name_from(credential: &Value) -> String {
    PersonName {
        family: member(credential, "surname"),
        given: member(credential, "given"),
        ..PersonName::default()
    }
    .to_value()
}

fn address_from(credential: &Value) -> String {
    let street = member(credential, "streetAddress");
    let mut address = PostalAddress {
        postal_code: member(credential, "postalCode"),
        ..PostalAddress::default()
    };
    let country = member(credential, "country");
    if !country.is_empty() {
        address.country = country.to_ascii_uppercase();
    }
    if address.is_korean() {
        address.road = street;
    } else {
        let (line1, line2) = street.split_once('\n').unwrap_or((street.as_str(), ""));
        line1.trim().clone_into(&mut address.line1);
        line2.trim().clone_into(&mut address.line2);
        address.city = member(credential, "city");
        address.region = member(credential, "territory");
    }
    address.to_value()
}

fn member(credential: &Value, name: &str) -> String {
    match credential.get(name) {
        Some(field) if field.is_object() => scalar(field.get("value")),
        other => scalar(other),
    }
}

fn scalar(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

// Vault가 내보낸 항목은 확장에 원래 타입을 적어 두어 그대로 돌아온다. 그 밖에는 자격 증명 유형이 가장 많이 겹치는 타입을 고른다.
fn pick_type(cxf: &Value, credentials: &[Value]) -> Option<&'static ItemTypeSpec> {
    let declared = cxf
        .get("extensions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|e| e.get("name").and_then(Value::as_str) == Some(EXTENSION))
        .and_then(|e| e.get("itemType"))
        .and_then(Value::as_str)
        .and_then(registry::item_type);
    if declared.is_some() {
        return declared;
    }
    let kinds: Vec<&str> = credentials
        .iter()
        .filter_map(|c| c.get("type").and_then(Value::as_str))
        .filter(|k| !matches!(*k, "note" | "custom-fields"))
        .collect();
    let types = registry::item_types();
    let best = types
        .iter()
        .map(|t| (kinds.iter().filter(|k| t.cxf.contains(k)).count(), t))
        .filter(|(score, _)| *score > 0)
        .fold(
            None,
            |best: Option<(usize, &'static ItemTypeSpec)>, (score, t)| match best {
                Some((top, _)) if top >= score => best,
                _ => Some((score, t)),
            },
        );
    if let Some((_, spec)) = best {
        return Some(spec);
    }
    let fallback = if kinds.is_empty()
        && credentials
            .iter()
            .any(|c| c.get("type").and_then(Value::as_str) == Some("note"))
    {
        "secure-note"
    } else {
        "blank"
    };
    registry::item_type(fallback)
}

fn pem_to_der(pem: &str) -> Option<Vec<u8>> {
    let body = pem.trim().strip_prefix(PEM_BEGIN)?.strip_suffix(PEM_END)?;
    let compact: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    STANDARD.decode(compact).ok()
}

fn der_to_pem(b64url: &str) -> Option<String> {
    let der = URL_SAFE_NO_PAD.decode(b64url).ok()?;
    let body = STANDARD.encode(der);
    let mut pem = String::from(PEM_BEGIN);
    pem.push('\n');
    for line in body.as_bytes().chunks(64) {
        pem.push_str(std::str::from_utf8(line).ok()?);
        pem.push('\n');
    }
    pem.push_str(PEM_END);
    pem.push('\n');
    Some(pem)
}

mod otpauth {
    use std::fmt::Write as _;

    use serde_json::{Map, Value, json};

    pub fn parse(uri: &str) -> Option<Map<String, Value>> {
        let rest = uri.strip_prefix("otpauth://totp/")?;
        let (label, query) = rest.split_once('?').unwrap_or((rest, ""));
        let label = decode(label)?;
        let (label_issuer, username) = match label.split_once(':') {
            Some((issuer, user)) => (Some(issuer.to_owned()), user.trim_start().to_owned()),
            None => (None, label),
        };
        let mut params = Map::new();
        for pair in query.split('&').filter(|p| !p.is_empty()) {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            params.insert(key.to_ascii_lowercase(), Value::String(decode(value)?));
        }
        let secret = params.get("secret")?.as_str()?.to_ascii_uppercase();
        let issuer = params
            .get("issuer")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or(label_issuer);
        let number = |key: &str, default: u64| {
            params
                .get(key)
                .and_then(Value::as_str)
                .map_or(Some(default), |v| v.parse().ok())
        };
        let algorithm = params
            .get("algorithm")
            .and_then(Value::as_str)
            .unwrap_or("SHA1")
            .to_ascii_lowercase();
        let mut totp = json!({
            "secret": secret,
            "period": number("period", 30)?,
            "digits": number("digits", 6)?,
            "algorithm": algorithm,
        });
        if !username.is_empty() {
            totp["username"] = Value::String(username);
        }
        if let Some(issuer) = issuer {
            totp["issuer"] = Value::String(issuer);
        }
        totp.as_object().cloned()
    }

    pub fn build(totp: &Value) -> Option<String> {
        let secret = totp.get("secret")?.as_str()?;
        let issuer = totp.get("issuer").and_then(Value::as_str);
        let username = totp.get("username").and_then(Value::as_str).unwrap_or_default();
        let mut uri = String::from("otpauth://totp/");
        if let Some(issuer) = issuer {
            uri.push_str(&encode(issuer));
            uri.push(':');
        }
        uri.push_str(&encode(username));
        let _ = write!(uri, "?secret={}", encode(secret));
        if let Some(issuer) = issuer {
            let _ = write!(uri, "&issuer={}", encode(issuer));
        }
        let algorithm = totp.get("algorithm").and_then(Value::as_str).unwrap_or("sha1");
        let digits = totp.get("digits").and_then(Value::as_u64).unwrap_or(6);
        let period = totp.get("period").and_then(Value::as_u64).unwrap_or(30);
        let _ = write!(
            uri,
            "&algorithm={}&digits={digits}&period={period}",
            algorithm.to_ascii_uppercase()
        );
        Some(uri)
    }

    fn encode(text: &str) -> String {
        text.bytes().fold(String::new(), |mut out, b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                out.push(char::from(b));
            } else {
                let _ = write!(out, "%{b:02X}");
            }
            out
        })
    }

    fn decode(text: &str) -> Option<String> {
        let bytes = text.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while let Some(&b) = bytes.get(i) {
            if b == b'%' {
                let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 3;
            } else {
                out.push(if b == b'+' { b' ' } else { b });
                i += 1;
            }
        }
        String::from_utf8(out).ok()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{CxfError, Leftover, export, import};
    use std::collections::BTreeMap;

    use crate::model::{Field, Item, ItemId, PersonName, PostalAddress, Script, Secret};
    use crate::registry::{self, FieldKind};

    const TOTP: &str = "otpauth://totp/GitHub:octo%40example.com?secret=JBSWY3DPEHPK3PXP&issuer=GitHub&algorithm=SHA1&digits=6&period=30";
    const PASSKEY: &str = r#"{"credentialId":"AAEC","key":"MIGH","rpId":"github.com","userDisplayName":"Octo","userHandle":"AQID","username":"octo"}"#;
    const PRIVATE_KEY: &str = "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEIGQhWxMbWzsMr9Pz3Fh0w1j8m0nEqA4bJw1lP0yq8wYk\n-----END PRIVATE KEY-----\n";

    fn sample(kind: FieldKind, id: &str) -> String {
        match kind {
            FieldKind::Date => "2026-01-02".into(),
            FieldKind::MonthYear => "2027-03".into(),
            FieldKind::Boolean => "true".into(),
            FieldKind::Number => "5432".into(),
            FieldKind::Country => "KR".into(),
            FieldKind::Totp => TOTP.into(),
            FieldKind::Passkey => PASSKEY.into(),
            FieldKind::ConcealedMultiline => PRIVATE_KEY.into(),
            FieldKind::Name => r#"{"family":"류","given":"현승","familyLatin":"Ryu","givenLatin":"Hyunseung"}"#.into(),
            FieldKind::Address => {
                r#"{"country":"KR","postalCode":"18280","road":"경기도 화성시 봉정로 45","detail":"101동","latin":"45, Bongjeong-ro, Hwaseong-si, Gyeonggi-do"}"#.into()
            }
            _ => format!("value of {id}"),
        }
    }

    fn filled(item_type: &str) -> Item {
        let mut item = Item::new(ItemId("item-1".into()), item_type, "Sample", 1_000);
        for field in registry::item_type(item_type).map_or_default(|t| t.fields) {
            item.fields
                .insert(field.id.into(), Field::new(sample(field.kind, field.id)));
        }
        item
    }

    fn values(item: &Item) -> BTreeMap<&str, &str> {
        item.fields
            .iter()
            .map(|(id, f)| (id.as_str(), f.value.expose()))
            .collect()
    }

    #[test]
    fn every_type_survives_a_round_trip() -> Result<(), CxfError> {
        for spec in registry::item_types() {
            let item = filled(spec.id);
            let back = import(&export(&item)?, item.id.clone(), item.updated_ms)?;
            assert_eq!(back.item.item_type, spec.id);
            assert_eq!(values(&back.item), values(&item), "{}", spec.id);
            assert!(back.leftovers.is_empty(), "{}: {:?}", spec.id, back.leftovers);
        }
        Ok(())
    }

    #[test]
    fn login_uses_standard_credentials() -> Result<(), CxfError> {
        let cxf = export(&filled("login"))?;
        let kinds: Vec<&str> = cxf["credentials"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c["type"].as_str())
            .collect();
        assert_eq!(kinds, ["basic-auth", "totp", "passkey", "note", "custom-fields"]);
        assert_eq!(cxf["credentials"][0]["password"]["fieldType"], "concealed-string");
        assert_eq!(cxf["credentials"][1]["secret"], "JBSWY3DPEHPK3PXP");
        assert_eq!(cxf["credentials"][1]["username"], "octo@example.com");
        assert_eq!(cxf["scope"]["urls"][0], "value of website");
        Ok(())
    }

    #[test]
    fn types_without_a_cxf_match_become_custom_fields() -> Result<(), CxfError> {
        let cxf = export(&filled("bank-account"))?;
        let kinds: Vec<&str> = cxf["credentials"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c["type"].as_str())
            .collect();
        assert_eq!(kinds, ["note", "custom-fields"]);
        assert_eq!(cxf["extensions"][0]["itemType"], "bank-account");
        Ok(())
    }

    #[test]
    fn imports_from_another_manager() -> Result<(), CxfError> {
        let cxf = json!({
            "id": "AAAA",
            "title": "Example",
            "scope": { "urls": ["https://example.com"], "androidApps": [] },
            "credentials": [
                { "type": "basic-auth",
                  "username": { "fieldType": "string", "value": "me" },
                  "password": { "fieldType": "concealed-string", "value": "pw" } },
                { "type": "totp", "secret": "jbswy3dpehpk3pxp", "period": 30, "digits": 6, "algorithm": "sha1", "username": "me" },
                { "type": "custom-fields", "fields": [{ "fieldType": "string", "value": "blue", "label": "Favorite color" }] },
            ],
        });
        let imported = import(&cxf, ItemId("new".into()), 0)?;
        let field = |id: &str| imported.item.fields.get(id).map(|v| v.value.expose().to_owned());
        assert_eq!(imported.item.item_type, "login");
        assert_eq!(field("username").as_deref(), Some("me"));
        assert_eq!(field("website").as_deref(), Some("https://example.com"));
        assert_eq!(
            field("otp").as_deref(),
            Some("otpauth://totp/me?secret=jbswy3dpehpk3pxp&algorithm=SHA1&digits=6&period=30")
        );
        assert_eq!(
            imported.leftovers,
            [Leftover {
                label: "Favorite color".into(),
                value: Secret::new("blue")
            }]
        );
        Ok(())
    }

    #[test]
    fn every_website_goes_into_the_scope() -> Result<(), CxfError> {
        let mut item = Item::new(ItemId("w".into()), "login", "Two sites", 0);
        item.fields
            .insert("website".into(), Field::new("https://a.example"));
        let mut extra = Field::new("https://b.example");
        extra.kind = Some("url".into());
        extra.label = Some("웹사이트".into());
        item.fields.insert("c1".into(), extra);
        let cxf = export(&item)?;
        assert_eq!(
            cxf["scope"]["urls"],
            json!(["https://a.example", "https://b.example"])
        );
        Ok(())
    }

    #[test]
    fn extra_urls_stay_websites() -> Result<(), CxfError> {
        let cxf = json!({
            "id": "AAAA", "title": "Two sites",
            "scope": { "urls": ["https://a.example", "https://b.example"], "androidApps": [] },
            "credentials": [{ "type": "basic-auth", "username": { "fieldType": "string", "value": "me" } }],
        });
        let imported = import(&cxf, ItemId("new".into()), 0)?;
        assert_eq!(imported.leftovers, []);
        assert_eq!(imported.urls, ["https://b.example"]);
        Ok(())
    }

    #[test]
    fn picks_a_type_from_the_credentials() -> Result<(), CxfError> {
        let cases = [
            (
                json!([{ "type": "wifi", "ssid": { "fieldType": "string", "value": "home" } }]),
                "wifi",
            ),
            (
                json!([{ "type": "note", "content": { "fieldType": "string", "value": "hi" } }]),
                "secure-note",
            ),
            (json!([{ "type": "custom-fields", "fields": [] }]), "blank"),
            (json!([{ "type": "drivers-license" }]), "drivers-license"),
        ];
        for (credentials, expected) in cases {
            let cxf = json!({ "id": "AAAA", "title": "t", "credentials": credentials });
            assert_eq!(import(&cxf, ItemId("x".into()), 0)?.item.item_type, expected);
        }
        Ok(())
    }

    #[test]
    fn rejects_items_without_credentials() {
        let cxf = json!({ "id": "AAAA", "title": "t" });
        assert_eq!(
            import(&cxf, ItemId("x".into()), 0).err(),
            Some(CxfError::Malformed)
        );
    }

    #[test]
    fn unparseable_totp_falls_back_to_a_custom_field() -> Result<(), CxfError> {
        let mut item = Item::new(ItemId("i".into()), "login", "t", 0);
        item.fields.insert("otp".into(), Field::new("not a uri"));
        let cxf = export(&item)?;
        let custom = &cxf["credentials"][0];
        assert_eq!(custom["type"], "custom-fields");
        assert_eq!(custom["fields"][0]["value"], Value::String("not a uri".into()));
        Ok(())
    }

    #[test]
    fn reads_names_and_addresses_from_other_managers() -> Result<(), CxfError> {
        let cxf = json!({
            "id": "AAAA",
            "title": "Me",
            "credentials": [
                { "type": "person-name", "given": { "fieldType": "string", "value": "Jane" }, "surname": { "fieldType": "string", "value": "Doe" } },
                { "type": "address",
                  "streetAddress": { "fieldType": "string", "value": "1 Infinite Loop\nSuite 2" },
                  "city": { "fieldType": "string", "value": "Cupertino" },
                  "territory": { "fieldType": "subdivision-code", "value": "CA" },
                  "postalCode": { "fieldType": "string", "value": "95014" },
                  "country": { "fieldType": "country-code", "value": "us" },
                  "tel": { "fieldType": "string", "value": "+1 408 555 0100" } },
            ],
        });
        let imported = import(&cxf, ItemId("me".into()), 0)?;
        assert_eq!(imported.item.item_type, "identity");
        let raw = |id: &str| {
            imported
                .item
                .fields
                .get(id)
                .map_or_default(|f| f.value.expose().to_owned())
        };
        let name = PersonName::parse(&raw("name")).unwrap_or_default();
        assert_eq!(name.full(Script::Hangul), "Jane Doe");
        let address = PostalAddress::parse(&raw("address")).unwrap_or_default();
        assert_eq!(address.country, "US");
        assert_eq!(address.line2, "Suite 2");
        assert_eq!(raw("phone"), "+1 408 555 0100");
        assert_eq!(imported.leftovers, []);
        Ok(())
    }
}
