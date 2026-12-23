use std::cmp::Ordering;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::{Field, Item, Section, position};
use crate::registry::{self, FieldKind, FieldSpec, ItemTypeSpec, OpError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Place {
    Before,
    After,
}

#[derive(Debug)]
pub struct Resolved<'a> {
    pub id: &'a str,
    pub field: &'a Field,
    pub template: Option<&'static FieldSpec>,
    pub kind: FieldKind,
    pub label: String,
    pub section: Option<&'a str>,
    pub concealed: bool,
    pub fill: Option<&'a str>,
}

pub fn spec(item: &Item) -> Result<&'static ItemTypeSpec, OpError> {
    registry::item_type(&item.item_type).ok_or_else(|| OpError::UnknownItemType(item.item_type.clone()))
}

pub fn resolve<'a>(spec: &ItemTypeSpec, id: &'a str, field: &'a Field) -> Resolved<'a> {
    let template = spec.field(id);
    let kind = field
        .kind
        .as_deref()
        .and_then(|kind| kind.parse().ok())
        .or(template.map(|t| t.kind))
        .unwrap_or(FieldKind::Text);
    Resolved {
        id,
        field,
        template,
        kind,
        label: field
            .label
            .clone()
            .or_else(|| template.map(|t| t.label.ko.to_owned()))
            .unwrap_or_else(|| id.to_owned()),
        // 위치가 매겨진 필드는 섹션도 함께 적혀 있다. 그래서 None이 "섹션 밖"을 뜻할 수 있다.
        section: if field.position.is_some() {
            field.section.as_deref()
        } else {
            field.section.as_deref().or(template.and_then(|t| t.section))
        },
        concealed: field.concealed.unwrap_or(kind.concealed()),
        fill: field.fill.as_deref().or(template.and_then(|t| t.fill)),
    }
}

pub fn section_label(spec: &ItemTypeSpec, id: &str, section: Option<&Section>) -> String {
    section
        .and_then(|s| s.label.clone())
        .or_else(|| {
            spec.sections
                .iter()
                .find(|s| s.id == id)
                .map(|s| s.label.ko.to_owned())
        })
        .unwrap_or_default()
}

pub fn ordered<'a>(item: &'a Item, spec: &ItemTypeSpec) -> Vec<Resolved<'a>> {
    let mut fields: Vec<_> = item.fields.iter().map(|(id, f)| resolve(spec, id, f)).collect();
    let sections = section_order(item, spec);
    let rank = |section: Option<&str>| {
        section.map_or(0, |s| {
            1 + sections.iter().position(|x| x == s).unwrap_or(usize::MAX - 1)
        })
    };
    let template_index = |id: &str| spec.fields.iter().position(|f| f.id == id).unwrap_or(usize::MAX);
    fields.sort_by(|a, b| {
        rank(a.section)
            .cmp(&rank(b.section))
            .then_with(|| by_position(a.field.position.as_deref(), b.field.position.as_deref()))
            .then_with(|| template_index(a.id).cmp(&template_index(b.id)))
            .then_with(|| a.id.cmp(b.id))
    });
    fields
}

pub fn section_order(item: &Item, spec: &ItemTypeSpec) -> Vec<String> {
    let mut ids: Vec<String> = item.sections.keys().cloned().collect();
    for field in item.fields.iter().map(|(id, f)| resolve(spec, id, f)) {
        if let Some(section) = field.section
            && !ids.iter().any(|s| s == section)
        {
            ids.push(section.to_owned());
        }
    }
    let template_index = |id: &str| {
        spec.sections
            .iter()
            .position(|s| s.id == id)
            .unwrap_or(usize::MAX)
    };
    ids.sort_by(|a, b| {
        let pa = item.sections.get(a).map(|s| s.position.as_str());
        let pb = item.sections.get(b).map(|s| s.position.as_str());
        by_position(pa, pb)
            .then_with(|| template_index(a).cmp(&template_index(b)))
            .then_with(|| a.cmp(b))
    });
    ids
}

fn by_position(a: Option<&str>, b: Option<&str>) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => a.cmp(b),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

// 위치가 빠진 필드나 섹션이 있으면 지금 보이는 순서대로 위치를 다시 매긴다. 이후 이동은 원소 하나의 위치만 바꾼다.
pub fn materialize(item: &mut Item, spec: &ItemTypeSpec) {
    let sections = section_order(item, spec);
    if sections.iter().any(|s| !item.sections.contains_key(s)) {
        let mut last: Option<String> = None;
        for id in sections {
            let next = position::after(last.as_deref()).unwrap_or_default();
            item.sections
                .entry(id)
                .and_modify(|s| s.position.clone_from(&next))
                .or_insert_with(|| Section::new(next.clone()));
            last = Some(next);
        }
    }
    if item.fields.values().any(|f| f.position.is_none()) {
        let order: Vec<(String, Option<String>)> = ordered(item, spec)
            .iter()
            .map(|f| (f.id.to_owned(), f.section.map(str::to_owned)))
            .collect();
        let mut last: Option<String> = None;
        for (id, section) in order {
            let next = position::after(last.as_deref()).unwrap_or_default();
            if let Some(field) = item.fields.get_mut(&id) {
                field.position = Some(next.clone());
                field.section = section;
            }
            last = Some(next);
        }
    }
}

// 같은 섹션 안에서 기준 필드 앞이나 뒤, 기준이 없으면 섹션 맨 뒤 자리를 만든다.
pub fn slot(
    item: &Item,
    spec: &ItemTypeSpec,
    moving: Option<&str>,
    section: Option<&str>,
    anchor: Option<(&str, Place)>,
) -> Result<String, OpError> {
    let siblings: Vec<&str> = ordered(item, spec)
        .into_iter()
        .filter(|f| f.section == section && Some(f.id) != moving)
        .filter_map(|f| f.field.position.as_deref())
        .collect();
    let positions = siblings;
    let (lo, hi) = match anchor {
        None => (positions.last().copied(), None),
        Some((anchor, place)) => {
            let at = item
                .fields
                .get(anchor)
                .and_then(|f| f.position.as_deref())
                .and_then(|p| positions.iter().position(|x| *x == p))
                .ok_or_else(|| OpError::UnknownField {
                    item_type: spec.id.into(),
                    field: anchor.into(),
                })?;
            match place {
                Place::Before => (
                    at.checked_sub(1).and_then(|i| positions.get(i).copied()),
                    positions.get(at).copied(),
                ),
                Place::After => (positions.get(at).copied(), positions.get(at + 1).copied()),
            }
        }
    };
    position::between(lo, hi).ok_or(OpError::Input)
}

// 타입 템플릿의 섹션은 그 안에 필드가 생기기 전까지 아이템에 없다. 처음 쓰일 때 만든다.
pub fn ensure_section(item: &mut Item, spec: &ItemTypeSpec, id: &str) -> Result<(), OpError> {
    if item.sections.contains_key(id) {
        return Ok(());
    }
    if !spec.sections.iter().any(|s| s.id == id) {
        return Err(OpError::Input);
    }
    let position = section_slot(item, None, None)?;
    item.sections.insert(id.to_owned(), Section::new(position));
    Ok(())
}

pub fn section_slot(
    item: &Item,
    moving: Option<&str>,
    anchor: Option<(&str, Place)>,
) -> Result<String, OpError> {
    let mut positions: Vec<&str> = item
        .sections
        .iter()
        .filter(|(id, _)| Some(id.as_str()) != moving)
        .map(|(_, s)| s.position.as_str())
        .collect();
    positions.sort_unstable();
    let (lo, hi) = match anchor {
        None => (positions.last().copied(), None),
        Some((anchor, place)) => {
            let at = item
                .sections
                .get(anchor)
                .and_then(|s| positions.iter().position(|x| *x == s.position))
                .ok_or(OpError::Input)?;
            match place {
                Place::Before => (
                    at.checked_sub(1).and_then(|i| positions.get(i).copied()),
                    positions.get(at).copied(),
                ),
                Place::After => (positions.get(at).copied(), positions.get(at + 1).copied()),
            }
        }
    };
    position::between(lo, hi).ok_or(OpError::Input)
}

pub fn check_kind(kind: &str) -> Result<FieldKind, OpError> {
    kind.parse().map_err(|_| OpError::Input)
}

pub const URL_MATCHES: [&str; 5] = ["domain", "host", "exact", "regex", "never"];

pub fn check_url_match(mode: &str) -> Result<(), OpError> {
    URL_MATCHES.contains(&mode).then_some(()).ok_or(OpError::Input)
}

pub fn check_fill(fill: &str) -> Result<(), OpError> {
    registry::fill_kinds()
        .iter()
        .any(|k| k.id == fill)
        .then_some(())
        .ok_or(OpError::Input)
}
