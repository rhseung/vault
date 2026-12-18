use std::str::FromStr;

use serde::de::IntoDeserializer;
use serde::de::value::{Error as ValueError, StrDeserializer};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FieldKind {
    Text,
    Username,
    Password,
    Concealed,
    Multiline,
    ConcealedMultiline,
    Url,
    Email,
    Phone,
    Date,
    MonthYear,
    Number,
    Choice,
    Boolean,
    Country,
    Name,
    Address,
    Totp,
    RecoveryCodes,
    Passkey,
    CardNumber,
    Pin,
    File,
    KeyValue,
    Reference,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeRule {
    LastWriterWins,
    RecoveryCodes,
}

impl FromStr for FieldKind {
    type Err = ValueError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let de: StrDeserializer<'_, ValueError> = s.into_deserializer();
        Self::deserialize(de)
    }
}

impl FieldKind {
    pub fn concealed(self) -> bool {
        matches!(
            self,
            Self::Password
                | Self::Concealed
                | Self::ConcealedMultiline
                | Self::Totp
                | Self::RecoveryCodes
                | Self::Passkey
                | Self::CardNumber
                | Self::Pin
        )
    }

    pub fn merge(self) -> MergeRule {
        match self {
            Self::RecoveryCodes => MergeRule::RecoveryCodes,
            _ => MergeRule::LastWriterWins,
        }
    }

    // CXF EditableField의 fieldType. 값 형식(날짜 YYYY-MM-DD, 연월 YYYY-MM, 불리언 true/false)은 우리 저장 형식과 같다.
    pub fn cxf_field_type(self) -> &'static str {
        match self {
            kind if kind.concealed() => "concealed-string",
            Self::Email => "email",
            Self::Date => "date",
            Self::MonthYear => "year-month",
            Self::Number => "number",
            Self::Boolean => "boolean",
            Self::Country => "country-code",
            _ => "string",
        }
    }
}
