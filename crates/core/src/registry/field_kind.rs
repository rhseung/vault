use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum FieldKind {
    Text,
    Username,
    Concealed,
    Url,
    Email,
    Phone,
    Date,
    MonthYear,
    Totp,
    CardNumber,
    Pin,
    Note,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeRule {
    LastWriterWins,
}

impl FieldKind {
    pub fn concealed(self) -> bool {
        matches!(self, Self::Concealed | Self::Totp | Self::CardNumber | Self::Pin)
    }

    pub fn merge(self) -> MergeRule {
        MergeRule::LastWriterWins
    }
}
