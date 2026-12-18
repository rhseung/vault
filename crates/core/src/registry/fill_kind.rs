use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct FillKindSpec {
    pub id: &'static str,
    pub ko: &'static [&'static str],
    pub en: &'static [&'static str],
}
