use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Script {
    Hangul,
    Latin,
}

// 이름 필드 하나에 한글과 영문 표기를 함께 둔다. 영문은 여권 표기를 그대로 적는다.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PersonName {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub family: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub given: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub family_latin: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub given_latin: String,
}

impl PersonName {
    pub fn parse(value: &str) -> Option<Self> {
        serde_json::from_str(value).ok()
    }

    pub fn to_value(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn full(&self, script: Script) -> String {
        match script {
            Script::Hangul if !self.family.is_empty() || !self.given.is_empty() => {
                if is_hangul(&self.family) || is_hangul(&self.given) {
                    format!("{}{}", self.family, self.given)
                } else {
                    join(&self.given, &self.family)
                }
            }
            _ => join(&self.given_latin, &self.family_latin),
        }
    }

    pub fn family(&self, script: Script) -> &str {
        match script {
            Script::Hangul if !self.family.is_empty() => &self.family,
            _ => &self.family_latin,
        }
    }

    pub fn given(&self, script: Script) -> &str {
        match script {
            Script::Hangul if !self.given.is_empty() => &self.given,
            _ => &self.given_latin,
        }
    }

    pub fn fill(&self, token: &str, script: Script) -> Option<String> {
        let value = match token {
            "name" | "cc-name" => self.full(script),
            "family-name" => self.family(script).to_owned(),
            "given-name" => self.given(script).to_owned(),
            _ => return None,
        };
        (!value.is_empty()).then_some(value)
    }
}

fn is_hangul(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c, '\u{AC00}'..='\u{D7A3}' | '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}'))
}

fn join(first: &str, last: &str) -> String {
    [first, last]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::{PersonName, Script};

    fn me() -> PersonName {
        PersonName {
            family: "류".into(),
            given: "현승".into(),
            family_latin: "Ryu".into(),
            given_latin: "Hyunseung".into(),
        }
    }

    #[test]
    fn writes_korean_names_family_first_without_a_space() {
        assert_eq!(me().full(Script::Hangul), "류현승");
    }

    #[test]
    fn writes_latin_names_given_first() {
        assert_eq!(me().full(Script::Latin), "Hyunseung Ryu");
    }

    #[test]
    fn fills_parts_by_token() {
        assert_eq!(me().fill("family-name", Script::Latin).as_deref(), Some("Ryu"));
        assert_eq!(me().fill("given-name", Script::Hangul).as_deref(), Some("현승"));
        assert_eq!(me().fill("email", Script::Hangul), None);
    }

    #[test]
    fn falls_back_to_latin_when_there_is_no_korean_name() {
        let name = PersonName {
            family_latin: "Doe".into(),
            given_latin: "Jane".into(),
            ..PersonName::default()
        };
        assert_eq!(name.full(Script::Hangul), "Jane Doe");
        assert_eq!(name.fill("given-name", Script::Hangul).as_deref(), Some("Jane"));
    }

    #[test]
    fn round_trips_through_its_value() {
        assert_eq!(PersonName::parse(&me().to_value()), Some(me()));
    }
}
