use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::items::layout;
use crate::model::{Field, Item, ItemId, Revision, Secret, Section, position};
use crate::registry::{self, Env, FieldKind, OpError};

// 가져오기 형식이 만드는 중간 표현. 형식마다 Vault 타입과 필드 ID로 옮겨 오고, 자리가 없는 값은 custom에 둔다.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
pub struct Draft {
    #[serde(rename = "type")]
    pub item_type: String,
    pub title: String,
    #[serde(default)]
    pub fields: BTreeMap<String, Secret>,
    #[serde(default)]
    pub custom: Vec<CustomValue>,
    #[serde(default)]
    pub urls: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    // 원래 앱의 타입 이름. Vault 타입으로 바뀐 내역을 미리보기에 보여 준다.
    pub source_type: Option<String>,
    pub modified_ms: Option<u64>,
    // 원래 앱에서 보관한 항목. 보관함으로 들어간다.
    #[serde(default)]
    pub archived: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
pub struct CustomValue {
    pub label: String,
    pub value: Secret,
    // 필드 종류 ID. 비우면 text.
    pub kind: Option<String>,
    #[serde(default)]
    pub concealed: bool,
    // 섹션 이름. 같은 이름끼리 한 섹션이 된다.
    pub section: Option<String>,
}

impl Draft {
    pub fn login(title: &str) -> Self {
        Self {
            item_type: "login".into(),
            title: title.into(),
            fields: BTreeMap::new(),
            custom: Vec::new(),
            urls: Vec::new(),
            tags: Vec::new(),
            source_type: None,
            modified_ms: None,
            archived: false,
        }
    }

    // 이미 Item으로 만든 것(CXF)을 다시 초안으로 돌린다. 사용자 정의 필드는 라벨과 종류를 그대로 옮긴다.
    pub fn from_item(item: &Item) -> Self {
        let mut draft = Self {
            item_type: item.item_type.clone(),
            title: item.title.clone(),
            fields: BTreeMap::new(),
            custom: Vec::new(),
            urls: Vec::new(),
            tags: item.tags.clone(),
            source_type: None,
            modified_ms: None,
            archived: false,
        };
        for field in item.fields.values().filter(|f| f.label.is_some()) {
            draft.custom.push(CustomValue {
                label: field.label.clone().unwrap_or_default(),
                value: field.value.clone(),
                kind: field.kind.clone(),
                concealed: field.concealed.unwrap_or(false),
                section: field
                    .section
                    .as_ref()
                    .and_then(|s| item.sections.get(s))
                    .and_then(|s| s.label.clone()),
            });
        }
        for (id, field) in item.fields.iter().filter(|(_, f)| f.label.is_none()) {
            if !field.value.expose().is_empty() {
                draft.fields.insert(id.clone(), field.value.clone());
            }
        }
        draft
    }

    pub fn set(&mut self, field: &str, value: &str) {
        if !value.trim().is_empty() {
            self.fields.insert(field.into(), Secret::new(value));
        }
    }

    pub fn add(&mut self, label: &str, value: &str, concealed: bool) {
        if !value.trim().is_empty() {
            self.custom.push(CustomValue {
                label: label.into(),
                value: Secret::new(value),
                kind: None,
                concealed,
                section: None,
            });
        }
    }
}

pub fn to_item(
    draft: &Draft,
    id: ItemId,
    env: &Env,
    next_id: &mut dyn FnMut() -> String,
) -> Result<Item, OpError> {
    let spec = registry::item_type(&draft.item_type)
        .ok_or_else(|| OpError::UnknownItemType(draft.item_type.clone()))?;
    let title = if draft.title.trim().is_empty() {
        spec.name.ko.to_owned()
    } else {
        draft.title.trim().to_owned()
    };
    let mut item = Item::new(id, spec.id, title, draft.modified_ms.unwrap_or(env.now_ms));
    item.set_tags(&draft.tags);
    if draft.archived {
        item.archived_ms = Some(env.now_ms);
    }
    let mut custom: Vec<CustomValue> = Vec::new();
    for (field, value) in &draft.fields {
        if value.expose().is_empty() {
            continue;
        }
        match spec.field(field) {
            Some(template) => {
                item.fields.insert(template.id.into(), Field::new(value.expose()));
            }
            None => custom.push(CustomValue {
                label: field.clone(),
                value: value.clone(),
                kind: None,
                concealed: false,
                section: None,
            }),
        }
    }
    let url_field = spec
        .fields
        .iter()
        .find(|f| f.kind == FieldKind::Url)
        .map(|f| f.id);
    for url in draft.urls.iter().filter(|u| !u.trim().is_empty()) {
        match url_field {
            Some(field) if !item.fields.contains_key(field) => {
                item.fields.insert(field.into(), Field::new(url.trim()));
            }
            _ => custom.push(CustomValue {
                label: url_field
                    .and_then(|f| spec.field(f))
                    .map_or("URL".into(), |f| f.label.ko.to_owned()),
                value: Secret::new(url.trim()),
                kind: Some("url".into()),
                concealed: false,
                section: None,
            }),
        }
    }
    custom.extend(draft.custom.iter().cloned());
    layout::materialize(&mut item, spec);
    let mut sections: BTreeMap<String, String> = BTreeMap::new();
    let mut last_section = item.sections.values().map(|s| s.position.clone()).max();
    for value in custom.iter().filter(|c| !c.value.expose().is_empty()) {
        if let Some(kind) = &value.kind {
            layout::check_kind(kind)?;
        }
        let section = value
            .section
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|label| {
                sections
                    .entry(label.to_owned())
                    .or_insert_with(|| {
                        let id = next_id();
                        let position = position::after(last_section.as_deref()).unwrap_or_default();
                        last_section = Some(position.clone());
                        let mut section = Section::new(position);
                        section.label = Some(label.to_owned());
                        item.sections.insert(id.clone(), section);
                        id
                    })
                    .clone()
            });
        let mut field = Field::new(value.value.expose());
        field.kind = Some(value.kind.clone().unwrap_or_else(|| "text".into()));
        field.label = Some(value.label.clone());
        field.section = section;
        field.concealed = value.concealed.then_some(true);
        item.fields.insert(next_id(), field);
    }
    layout::materialize(&mut item, spec);
    Ok(item)
}

// 같은 사이트의 같은 아이디면 같은 항목으로 본다. 아이디나 주소가 없는 타입은 타입과 제목으로 본다.
pub fn duplicate_key(item: &Item) -> String {
    let field = |id: &str| item.fields.get(id).map_or("", |f| f.value.expose()).trim();
    let website = layout::spec(item)
        .ok()
        .and_then(|spec| spec.fields.iter().find(|f| f.kind == FieldKind::Url))
        .map_or("", |f| field(f.id));
    let user = field("username");
    if website.is_empty() && user.is_empty() {
        return format!("{}\n{}", item.item_type, item.title.trim().to_lowercase());
    }
    format!("{}\n{}\n{}", item.item_type, host(website), user.to_lowercase())
}

// 인증 앱에서 옮긴 코드에는 주소가 없다. 서비스 이름(발급자나 도메인의 이름 부분)과 아이디로 기존 로그인에 붙인다.
fn brand(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .chain(text.chars().filter(|c| !c.is_ascii() && c.is_alphanumeric()))
        .collect()
}

fn host_brand(url: &str) -> Option<String> {
    const SUFFIXES: [&str; 10] = ["com", "net", "org", "co", "or", "ac", "go", "ne", "gov", "edu"];
    let host = host(url);
    let mut labels = host.rsplit('.');
    labels.next()?;
    labels
        .find(|label| !SUFFIXES.contains(label))
        .map(brand)
        .filter(|b| !b.is_empty())
}

fn otp_only(item: &Item) -> bool {
    let has = |id: &str| {
        item.fields
            .get(id)
            .is_some_and(|f| !f.value.expose().trim().is_empty())
    };
    item.item_type == "login"
        && has("otp")
        && !has("password")
        && crate::items::structured::websites(item).is_empty()
}

fn attach(brand: &str, user: &str) -> String {
    format!("otp\n{brand}\n{}", user.trim().to_lowercase())
}

pub fn attach_key(item: &Item) -> Option<String> {
    if !otp_only(item) {
        return None;
    }
    let brand = brand(&item.title);
    let user = item.fields.get("username").map_or("", |f| f.value.expose());
    (!brand.is_empty()).then(|| attach(&brand, user))
}

// 기존 로그인이 받을 수 있는 키. 아이디 없이 옮겨 온 코드도 받도록 빈 아이디 키도 둔다.
pub fn attach_keys(item: &Item) -> Vec<String> {
    if item.item_type != "login"
        || item
            .fields
            .get("otp")
            .is_some_and(|f| !f.value.expose().is_empty())
    {
        return Vec::new();
    }
    let user = item.fields.get("username").map_or("", |f| f.value.expose());
    let mut brands: Vec<String> = crate::items::structured::websites(item)
        .into_iter()
        .filter_map(host_brand)
        .collect();
    brands.push(brand(&item.title));
    brands.retain(|b| !b.is_empty());
    brands.dedup();
    brands
        .iter()
        .flat_map(|b| [attach(b, user), attach(b, "")])
        .collect()
}

pub fn host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = host.split(':').next().unwrap_or_default().to_lowercase();
    host.strip_prefix("www.").map_or(host.clone(), str::to_owned)
}

// 들어온 값으로 빈 필드를 채운다. 값이 다르면 기존 값을 두고 들어온 값을 필드 기록에 남겨 잃지 않는다.
pub fn merge_into(
    existing: &mut Item,
    incoming: &Item,
    env: &Env,
    next_id: &mut dyn FnMut() -> String,
) -> bool {
    let mut changed = false;
    for (id, field) in &incoming.fields {
        let value = field.value.expose();
        if value.is_empty() {
            continue;
        }
        let custom = field.label.is_some();
        let target = if custom {
            existing
                .fields
                .iter()
                .find(|(_, f)| f.label == field.label && f.kind == field.kind)
                .map(|(k, _)| k.clone())
        } else {
            existing.fields.contains_key(id).then(|| id.clone())
        };
        if let Some(target) = target {
            let Some(slot) = existing.fields.get_mut(&target) else {
                continue;
            };
            if slot.value.expose().is_empty() {
                slot.value = field.value.clone();
                changed = true;
            } else if slot.value != field.value
                && !existing
                    .history
                    .iter()
                    .any(|r| r.field == target && r.value == field.value)
            {
                existing.history.push(Revision {
                    field: target,
                    value: field.value.clone(),
                    at: env.hlc.clone(),
                    base: None,
                });
                changed = true;
            }
        } else {
            let mut copy = field.clone();
            let last = existing.fields.values().filter_map(|f| f.position.clone()).max();
            copy.position = position::after(last.as_deref());
            if let Some(section) = &field.section
                && !existing.sections.contains_key(section)
            {
                copy.section = incoming
                    .sections
                    .get(section)
                    .and_then(|s| s.label.as_ref())
                    .and_then(|label| {
                        existing
                            .sections
                            .iter()
                            .find(|(_, s)| s.label.as_ref() == Some(label))
                            .map(|(k, _)| k.clone())
                    });
            }
            existing
                .fields
                .insert(if custom { next_id() } else { id.clone() }, copy);
            changed = true;
        }
    }
    let tags: Vec<String> = existing.tags.iter().chain(&incoming.tags).cloned().collect();
    let before = existing.tags.clone();
    existing.set_tags(tags);
    changed |= existing.tags != before;
    if changed {
        existing.updated_ms = env.now_ms;
    }
    changed
}
