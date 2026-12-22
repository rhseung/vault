use crate::model::{EnvTable, PersonName, PostalAddress, RecoveryCodes, Script};
use crate::registry::FieldKind;

// 필드 하나가 폼의 여러 칸을 채울 수 있다(이름 → 성, 이름, 전체 이름). 폼 칸의 autocomplete 토큰과 표기로 값을 고른다.
pub fn value(kind: FieldKind, raw: &str, token: &str, script: Script) -> Option<String> {
    match kind {
        FieldKind::Name => PersonName::parse(raw)?.fill(token, script),
        FieldKind::Address => PostalAddress::parse(raw)?.fill(token, script),
        _ => (!raw.is_empty()).then(|| raw.to_owned()),
    }
}

// 숨김이 아닌 필드라도 env 묶음처럼 안에 숨김 값을 품은 것은 그 부분을 빼고 보낸다.
pub fn visible(kind: FieldKind, raw: &str) -> String {
    match kind {
        FieldKind::KeyValue => EnvTable::parse(raw).map_or_default(|t| t.masked().to_string()),
        _ => raw.to_owned(),
    }
}

pub fn display(kind: FieldKind, raw: &str) -> Vec<String> {
    match kind {
        FieldKind::KeyValue => EnvTable::parse(raw).map_or_default(|table| {
            table
                .rows
                .iter()
                .map(|row| match row.value(crate::model::DEFAULT_PROFILE) {
                    Some(value) if !row.kind.concealed() => format!("{}={}", row.key, value.expose()),
                    _ => row.key.clone(),
                })
                .collect()
        }),
        FieldKind::Name => PersonName::parse(raw)
            .map_or_default(|name| dedupe(vec![name.full(Script::Hangul), name.full(Script::Latin)])),
        FieldKind::Address => PostalAddress::parse(raw).map_or_default(|address| {
            let mut lines = address.lines(Script::Hangul);
            if address.is_korean() && !address.latin.is_empty() {
                lines.push(address.street(Script::Latin));
            }
            lines
        }),
        _ => Vec::new(),
    }
}

// 숨김 필드라도 값이 아닌 겉모양(남은 복구 코드 수, 패스키 사용자 이름)은 목록과 상세에 보인다.
pub fn outline(kind: FieldKind, raw: &str) -> Vec<String> {
    match kind {
        FieldKind::RecoveryCodes => {
            let codes = RecoveryCodes::from_value(raw);
            if codes.0.is_empty() {
                Vec::new()
            } else {
                vec![format!("{} / {}", codes.remaining(), codes.0.len())]
            }
        }
        FieldKind::Passkey => serde_json::from_str::<serde_json::Value>(raw)
            .ok()
            .and_then(|v| {
                ["username", "userDisplayName", "rpId"].iter().find_map(|key| {
                    v.get(key)
                        .and_then(serde_json::Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                })
            })
            .into_iter()
            .collect(),
        _ => Vec::new(),
    }
}

fn dedupe(lines: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    for line in lines {
        if !line.is_empty() && !out.contains(&line) {
            out.push(line);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{display, outline, value};
    use crate::model::Script;
    use crate::registry::FieldKind;

    const NAME: &str = r#"{"family":"류","given":"현승","familyLatin":"Ryu","givenLatin":"Hyunseung"}"#;

    #[test]
    fn picks_the_part_a_form_asks_for() {
        assert_eq!(
            value(FieldKind::Name, NAME, "name", Script::Hangul).as_deref(),
            Some("류현승")
        );
        assert_eq!(
            value(FieldKind::Name, NAME, "given-name", Script::Latin).as_deref(),
            Some("Hyunseung")
        );
        assert_eq!(
            value(FieldKind::Text, "octo", "username", Script::Latin).as_deref(),
            Some("octo")
        );
    }

    #[test]
    fn shows_both_spellings_of_a_name() {
        assert_eq!(display(FieldKind::Name, NAME), ["류현승", "Hyunseung Ryu"]);
    }

    #[test]
    fn outlines_concealed_fields_without_their_values() {
        let codes = r#"[{"code":"aaaa1111","used":true},{"code":"bbbb2222"},{"code":"cccc3333"}]"#;
        assert_eq!(outline(FieldKind::RecoveryCodes, codes), ["2 / 3"]);
        let passkey = r#"{"rpId":"github.com","username":"octo","key":"secret"}"#;
        assert_eq!(outline(FieldKind::Passkey, passkey), ["octo"]);
        assert_eq!(outline(FieldKind::Password, "hunter2"), Vec::<String>::new());
    }
}
