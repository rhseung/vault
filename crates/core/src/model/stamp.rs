use std::collections::BTreeMap;

use super::{Field, Hlc, Item, Revision, Secret, Stamp};

pub const HISTORY_PER_FIELD: usize = 20;

pub const TITLE: &str = "title";
pub const TYPE: &str = "type";
pub const TAGS: &str = "tags";
pub const TRASHED: &str = "trashed";
pub const ARCHIVED: &str = "archived";
pub const DRAFT: &str = "draft";
pub const FAVORITE: &str = "favorite";
pub const COLOR: &str = "color";
pub const ICON: &str = "icon";

pub fn field(id: &str, attr: &str) -> String {
    format!("f/{id}/{attr}")
}

pub fn section(id: &str, attr: &str) -> String {
    format!("s/{id}/{attr}")
}

pub fn field_tomb(id: &str) -> String {
    format!("f/{id}")
}

pub fn section_tomb(id: &str) -> String {
    format!("s/{id}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Register<'a> {
    Text(&'a str),
    MaybeText(Option<&'a str>),
    MaybeFlag(Option<bool>),
    Flag(bool),
    List(&'a [String]),
    MaybeNumber(Option<u64>),
}

impl Item {
    pub fn registers(&self) -> BTreeMap<String, Register<'_>> {
        let mut out = BTreeMap::new();
        out.insert(TITLE.to_owned(), Register::Text(&self.title));
        out.insert(TYPE.to_owned(), Register::Text(&self.item_type));
        out.insert(TAGS.to_owned(), Register::List(&self.tags));
        out.insert(TRASHED.to_owned(), Register::MaybeNumber(self.trashed_ms));
        out.insert(ARCHIVED.to_owned(), Register::MaybeNumber(self.archived_ms));
        out.insert(DRAFT.to_owned(), Register::Flag(self.draft));
        out.insert(FAVORITE.to_owned(), Register::Flag(self.favorite));
        out.insert(COLOR.to_owned(), Register::MaybeText(self.color.as_deref()));
        out.insert(ICON.to_owned(), Register::MaybeText(self.icon.as_deref()));
        for (id, f) in &self.fields {
            out.insert(field(id, "value"), Register::Text(f.value.expose()));
            out.insert(field(id, "kind"), Register::MaybeText(f.kind.as_deref()));
            out.insert(field(id, "label"), Register::MaybeText(f.label.as_deref()));
            out.insert(field(id, "section"), Register::MaybeText(f.section.as_deref()));
            out.insert(field(id, "position"), Register::MaybeText(f.position.as_deref()));
            out.insert(field(id, "concealed"), Register::MaybeFlag(f.concealed));
            out.insert(field(id, "reauth"), Register::Flag(f.reauth));
            out.insert(field(id, "fill"), Register::MaybeText(f.fill.as_deref()));
            out.insert(
                field(id, "url-match"),
                Register::MaybeText(f.url_match.as_deref()),
            );
            out.insert(field(id, "autosubmit"), Register::MaybeFlag(f.autosubmit));
        }
        for (id, s) in &self.sections {
            out.insert(section(id, "label"), Register::MaybeText(s.label.as_deref()));
            out.insert(section(id, "position"), Register::Text(&s.position));
        }
        out
    }

    // 액션은 값만 바꾸고, 어느 레지스터가 바뀌었는지는 여기서 이전 판과 비교해 찍는다.
    // 그래서 새 액션이 시각을 빠뜨려도 병합이 틀어지지 않는다.
    pub fn stamp(&mut self, before: Option<&Item>, now: &Hlc) {
        let changed: Vec<String> = {
            let old = before.map_or_default(Item::registers);
            self.registers()
                .into_iter()
                .filter(|(key, value)| old.get(key) != Some(value))
                .map(|(key, _)| key)
                .collect()
        };
        for key in changed {
            let base = before.and_then(|b| b.stamps.get(&key)).map(|s| s.at.clone());
            self.stamps.insert(
                key,
                Stamp {
                    at: now.clone(),
                    base,
                },
            );
        }
        let Some(before) = before else { return };
        for (id, field) in &before.fields {
            if !self.fields.contains_key(id) {
                self.removed.insert(field_tomb(id), now.clone());
                let mut dead = field.clone();
                dead.value = Secret::new("");
                self.dead_fields.insert(id.clone(), dead);
            }
        }
        for (id, section) in &before.sections {
            if !self.sections.contains_key(id) {
                self.removed.insert(section_tomb(id), now.clone());
                self.dead_sections.insert(id.clone(), section.clone());
            }
        }
        self.dead_fields.retain(|id, _| !self.fields.contains_key(id));
        self.dead_sections.retain(|id, _| !self.sections.contains_key(id));
    }

    // 비밀번호처럼 고르는 필드는 값을 바꿀 때 이전 값을 기록에 남긴다. at은 이전 값을 쓴 시각이라
    // 새 값의 base와 같아서 동시 수정 충돌로는 보이지 않는다.
    pub fn remember(&mut self, before: &Item, keep: impl Fn(&str, &Field) -> bool) {
        for (id, old) in &before.fields {
            let Some(stamp) = before.stamps.get(&field(id, "value")) else {
                continue;
            };
            let changed = self.fields.get(id).is_some_and(|new| new.value != old.value);
            if !changed || old.value.expose().is_empty() || !keep(id, old) {
                continue;
            }
            self.history.push(Revision {
                field: id.clone(),
                value: old.value.clone(),
                at: stamp.at.clone(),
                base: stamp.base.clone(),
            });
            let oldest = self
                .history
                .iter()
                .enumerate()
                .filter(|(_, r)| &r.field == id)
                .min_by(|(_, x), (_, y)| x.at.cmp(&y.at))
                .map(|(index, _)| index);
            if self.history.iter().filter(|r| &r.field == id).count() > HISTORY_PER_FIELD
                && let Some(index) = oldest
            {
                self.history.remove(index);
            }
        }
    }

    pub fn latest(&self, prefix: &str) -> Option<&Hlc> {
        self.stamps
            .range(prefix.to_owned()..)
            .take_while(|(key, _)| key.starts_with(prefix))
            .map(|(_, s)| &s.at)
            .max()
    }

    pub fn observed(&self) -> impl Iterator<Item = &Hlc> {
        self.stamps.values().map(|s| &s.at).chain(self.removed.values())
    }
}

#[cfg(test)]
mod tests {
    use super::{field, field_tomb};
    use crate::model::{Field, Hlc, Item, ItemId};

    fn item() -> Item {
        let mut item = Item::new(ItemId("i".into()), "login", "GitHub", 0);
        item.fields.insert("password".into(), Field::new("one"));
        item.fields.insert("username".into(), Field::new("octo"));
        item
    }

    #[test]
    fn stamps_only_what_changed() {
        let first = Hlc::new(1, 0, "mac");
        let mut a = item();
        a.stamp(None, &first);
        let mut b = a.clone();
        b.fields.insert("password".into(), Field::new("two"));
        let second = Hlc::new(2, 0, "mac");
        b.stamp(Some(&a), &second);
        let pw = b.stamps.get(&field("password", "value"));
        assert!(pw.is_some_and(|s| s.at == second && s.base.as_ref() == Some(&first)));
        let user = b.stamps.get(&field("username", "value"));
        assert!(user.is_some_and(|s| s.at == first));
    }

    #[test]
    fn removing_a_field_leaves_a_tombstone() {
        let mut a = item();
        a.stamp(None, &Hlc::new(1, 0, "mac"));
        let mut b = a.clone();
        b.fields.remove("username");
        let now = Hlc::new(2, 0, "mac");
        b.stamp(Some(&a), &now);
        assert_eq!(b.removed.get(&field_tomb("username")), Some(&now));
        assert!(
            b.dead_fields
                .get("username")
                .is_some_and(|f| f.value.expose().is_empty())
        );
    }
}
