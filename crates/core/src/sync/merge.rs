use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use zeroize::Zeroizing;

use crate::model::stamp::{self, ARCHIVED, COLOR, DRAFT, FAVORITE, ICON, TAGS, TITLE, TRASHED, TYPE};
use crate::model::{Field, Hlc, Item, RecoveryCode, Revision, Secret, Section, Stamp};
use crate::registry::{self, FieldKind, ItemTypeSpec, MergeRule};

pub use crate::model::stamp::HISTORY_PER_FIELD;

// 같은 항목의 두 판을 합친다. 교환, 결합, 멱등이라 어느 기기에서 어떤 순서로 합쳐도 같은 결과가 나온다.
// CKSyncEngine의 serverRecordChanged에서 서버 판과 내 판을 넣고, 결과를 다시 보낸다.
pub fn merge(a: &Item, b: &Item) -> Item {
    let mut m = Merger {
        a,
        b,
        stamps: BTreeMap::new(),
        history: a.history.iter().chain(&b.history).cloned().collect(),
    };
    let mut out = Item::new(
        a.id.clone(),
        m.text(TYPE, &a.item_type, &b.item_type),
        m.text(TITLE, &a.title, &b.title),
        a.updated_ms.max(b.updated_ms),
    );
    out.schema = a.schema.max(b.schema);
    out.tags = m.lww(TAGS, a.tags.clone(), b.tags.clone()).0;
    out.trashed_ms = m.lww(TRASHED, a.trashed_ms, b.trashed_ms).0;
    out.archived_ms = m.lww(ARCHIVED, a.archived_ms, b.archived_ms).0;
    out.draft = m.lww(DRAFT, a.draft, b.draft).0;
    out.favorite = m.lww(FAVORITE, a.favorite, b.favorite).0;
    out.color = m.lww(COLOR, a.color.clone(), b.color.clone()).0;
    out.icon = m.lww(ICON, a.icon.clone(), b.icon.clone()).0;
    out.removed = tombstones(a, b);
    let spec = registry::item_type(&out.item_type);
    let mut fields = BTreeMap::new();
    for id in keys(&[&a.fields, &a.dead_fields, &b.fields, &b.dead_fields]) {
        let fa = a.fields.get(id).or_else(|| a.dead_fields.get(id));
        let fb = b.fields.get(id).or_else(|| b.dead_fields.get(id));
        let prefix = format!("{}/", stamp::field_tomb(id));
        let field = match (fa, fb) {
            (Some(fa), Some(fb)) => m.field(id, fa, fb, spec),
            (Some(f), None) => m.copy(a, &prefix, f.clone()),
            (None, Some(f)) => m.copy(b, &prefix, f.clone()),
            (None, None) => continue,
        };
        fields.insert(id.clone(), field);
    }
    let mut sections = BTreeMap::new();
    for id in keys(&[&a.sections, &a.dead_sections, &b.sections, &b.dead_sections]) {
        let sa = a.sections.get(id).or_else(|| a.dead_sections.get(id));
        let sb = b.sections.get(id).or_else(|| b.dead_sections.get(id));
        let prefix = format!("{}/", stamp::section_tomb(id));
        let section = match (sa, sb) {
            (Some(sa), Some(sb)) => m.section(id, sa, sb),
            (Some(s), None) => m.copy(a, &prefix, s.clone()),
            (None, Some(s)) => m.copy(b, &prefix, s.clone()),
            (None, None) => continue,
        };
        sections.insert(id.clone(), section);
    }
    out.unknown = extras(&a.unknown, &b.unknown, a.latest(""), b.latest(""));
    out.stamps = m.stamps;
    for (id, mut field) in fields {
        let tomb = stamp::field_tomb(&id);
        let value_at = out.stamps.get(&stamp::field(&id, "value")).map(|s| &s.at);
        if out
            .removed
            .get(&tomb)
            .is_some_and(|t| value_at.is_none_or(|v| v <= t))
        {
            field.value = Secret::new("");
        }
        if dead(&out, &tomb) {
            out.dead_fields.insert(id, field);
        } else {
            out.fields.insert(id, field);
        }
    }
    for (id, section) in sections {
        if dead(&out, &stamp::section_tomb(&id)) {
            out.dead_sections.insert(id, section);
        } else {
            out.sections.insert(id, section);
        }
    }
    out.history = trim(m.history, &out);
    out
}

struct Merger<'a> {
    a: &'a Item,
    b: &'a Item,
    stamps: BTreeMap<String, Stamp>,
    history: Vec<Revision>,
}

impl Merger<'_> {
    // 시각이 같으면 값으로 정한다. 그래야 시각이 없는 옛 항목끼리도 순서와 상관없이 같은 값이 남는다.
    fn lww<T: Ord>(&mut self, key: &str, va: T, vb: T) -> (T, bool) {
        let sa = self.a.stamps.get(key);
        let sb = self.b.stamps.get(key);
        let a_wins = (sa, &va) >= (sb, &vb);
        if let Some(stamp) = if a_wins { sa } else { sb } {
            self.stamps.insert(key.to_owned(), stamp.clone());
        }
        (if a_wins { va } else { vb }, a_wins)
    }

    fn text(&mut self, key: &str, va: &str, vb: &str) -> String {
        self.lww(key, va, vb).0.to_owned()
    }

    fn copy<T>(&mut self, from: &Item, prefix: &str, value: T) -> T {
        let owned = from
            .stamps
            .range(prefix.to_owned()..)
            .take_while(|(key, _)| key.starts_with(prefix));
        for (key, stamp) in owned {
            self.stamps.insert(key.clone(), stamp.clone());
        }
        value
    }

    fn field(&mut self, id: &str, fa: &Field, fb: &Field, spec: Option<&ItemTypeSpec>) -> Field {
        let key = stamp::field(id, "value");
        let (value, a_wins) = self.lww(&key, fa.value.expose(), fb.value.expose());
        let (winner, loser) = if a_wins { (fa, fb) } else { (fb, fa) };
        let (from_w, from_l) = if a_wins {
            (self.a, self.b)
        } else {
            (self.b, self.a)
        };
        if let (Some(sw), Some(sl)) = (from_w.stamps.get(&key), from_l.stamps.get(&key))
            && sw.at != sl.at
        {
            self.history.push(Revision {
                field: id.to_owned(),
                value: loser.value.clone(),
                at: sl.at.clone(),
                base: sl.base.clone(),
            });
        }
        let mut value = Secret::new(value);
        let kind = winner
            .kind
            .as_deref()
            .and_then(|k| k.parse::<FieldKind>().ok())
            .or_else(|| spec.and_then(|s| s.field(id)).map(|f| f.kind));
        if kind.map(FieldKind::merge) == Some(MergeRule::RecoveryCodes) {
            value = recovery_codes(&value, &loser.value);
        }
        let prefix = format!("{}/", stamp::field_tomb(id));
        Field {
            value,
            kind: self
                .lww(&stamp::field(id, "kind"), fa.kind.clone(), fb.kind.clone())
                .0,
            label: self
                .lww(&stamp::field(id, "label"), fa.label.clone(), fb.label.clone())
                .0,
            section: self
                .lww(
                    &stamp::field(id, "section"),
                    fa.section.clone(),
                    fb.section.clone(),
                )
                .0,
            position: self
                .lww(
                    &stamp::field(id, "position"),
                    fa.position.clone(),
                    fb.position.clone(),
                )
                .0,
            concealed: self
                .lww(&stamp::field(id, "concealed"), fa.concealed, fb.concealed)
                .0,
            reauth: self.lww(&stamp::field(id, "reauth"), fa.reauth, fb.reauth).0,
            fill: self
                .lww(&stamp::field(id, "fill"), fa.fill.clone(), fb.fill.clone())
                .0,
            url_match: self
                .lww(
                    &stamp::field(id, "url-match"),
                    fa.url_match.clone(),
                    fb.url_match.clone(),
                )
                .0,
            autosubmit: self
                .lww(&stamp::field(id, "autosubmit"), fa.autosubmit, fb.autosubmit)
                .0,
            unknown: extras(
                &fa.unknown,
                &fb.unknown,
                self.a.latest(&prefix),
                self.b.latest(&prefix),
            ),
        }
    }

    fn section(&mut self, id: &str, sa: &Section, sb: &Section) -> Section {
        let prefix = format!("{}/", stamp::section_tomb(id));
        Section {
            label: self
                .lww(&stamp::section(id, "label"), sa.label.clone(), sb.label.clone())
                .0,
            position: self.text(&stamp::section(id, "position"), &sa.position, &sb.position),
            unknown: extras(
                &sa.unknown,
                &sb.unknown,
                self.a.latest(&prefix),
                self.b.latest(&prefix),
            ),
        }
    }
}

fn keys<'a, V>(maps: &[&'a BTreeMap<String, V>]) -> BTreeSet<&'a String> {
    maps.iter().flat_map(|m| m.keys()).collect()
}

fn tombstones(a: &Item, b: &Item) -> BTreeMap<String, Hlc> {
    let mut out = a.removed.clone();
    for (key, at) in &b.removed {
        let slot = out.entry(key.clone()).or_insert_with(|| at.clone());
        if at > slot {
            *slot = at.clone();
        }
    }
    out
}

// 묘비보다 나중에 고친 것이 있으면 살린다. 삭제와 수정이 동시면 시각이 큰 쪽이 이긴다.
fn dead(item: &Item, tomb: &str) -> bool {
    item.removed
        .get(tomb)
        .is_some_and(|at| item.latest(&format!("{tomb}/")).is_none_or(|latest| latest <= at))
}

// 진 쓰기는 모두 남겨 둔다. 어떤 쓰기가 "보지 못하고 진" 것인지는 다른 쓰기의 base를 봐야 알 수 있어서,
// 합칠 때 걸러 내면 합친 순서에 따라 기록이 달라진다. 거르는 것은 보여 줄 때(conflicts) 한다.
// 묘비보다 오래된 값은 지운 필드의 값이므로 여기서 버린다.
fn trim(mut history: Vec<Revision>, item: &Item) -> Vec<Revision> {
    history.sort_by(Revision::cmp_key);
    history.dedup_by(|x, y| x.cmp_key(y) == Ordering::Equal);
    history.retain(|r| {
        item.removed
            .get(&stamp::field_tomb(&r.field))
            .is_none_or(|t| *t < r.at)
    });
    let mut kept: BTreeMap<String, usize> = BTreeMap::new();
    history.retain(|r| {
        let count = kept.entry(r.field.clone()).or_default();
        *count += 1;
        *count <= HISTORY_PER_FIELD
    });
    history
}

// 다른 기기와 동시에 고쳐서 진 값. 현재 값이나 다른 쓰기가 이미 본 값, 현재 값과 같은 값은 뺀다.
pub fn conflicts<'a>(item: &'a Item, field: &str) -> Vec<&'a Revision> {
    let current = item.stamps.get(&stamp::field(field, "value"));
    let value = item.fields.get(field).map(|f| f.value.expose());
    let mine = || item.history.iter().filter(move |r| r.field == field);
    let mut seen_values = BTreeSet::new();
    mine()
        .filter(|r| {
            let saw = |base: Option<&Hlc>| base.is_some_and(|b| *b >= r.at);
            !current.is_some_and(|s| s.at == r.at || saw(s.base.as_ref()))
                && !mine().any(|o| o.at != r.at && saw(o.base.as_ref()))
                && value != Some(r.value.expose())
                && seen_values.insert(r.value.expose())
        })
        .collect()
}

fn extras(
    a: &BTreeMap<String, ciborium::Value>,
    b: &BTreeMap<String, ciborium::Value>,
    latest_a: Option<&Hlc>,
    latest_b: Option<&Hlc>,
) -> BTreeMap<String, ciborium::Value> {
    let (first, second) = if latest_a >= latest_b { (a, b) } else { (b, a) };
    let mut out = second.clone();
    out.extend(first.iter().map(|(k, v)| (k.clone(), v.clone())));
    out
}

// 한 번 쓴 복구 코드는 어느 기기에서 썼든 계속 쓴 것으로 둔다.
fn recovery_codes(winner: &Secret, loser: &Secret) -> Secret {
    let Ok(mut codes) = serde_json::from_str::<Vec<RecoveryCode>>(winner.expose()) else {
        return winner.clone();
    };
    let Ok(other) = serde_json::from_str::<Vec<RecoveryCode>>(loser.expose()) else {
        return winner.clone();
    };
    for code in &mut codes {
        code.used |= other.iter().any(|o| o.used && o.code == code.code);
    }
    match serde_json::to_string(&codes) {
        Ok(json) => Secret::new(Zeroizing::new(json).as_str()),
        Err(_) => winner.clone(),
    }
}
