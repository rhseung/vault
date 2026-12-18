use serde::Serialize;

use super::FieldKind;

#[derive(Debug, Serialize)]
pub struct Text {
    pub ko: &'static str,
    pub en: &'static str,
}

#[derive(Debug, Serialize)]
pub struct FieldSpec {
    pub id: &'static str,
    pub kind: FieldKind,
    pub fill: Option<&'static str>,
    pub label: Text,
}

#[derive(Debug, Serialize)]
pub struct ItemTypeSpec {
    pub id: &'static str,
    pub cxf: &'static str,
    pub icon: &'static str,
    pub name: Text,
    pub fields: &'static [FieldSpec],
}

impl ItemTypeSpec {
    pub fn field(&self, id: &str) -> Option<&'static FieldSpec> {
        self.fields.iter().find(|f| f.id == id)
    }
}
