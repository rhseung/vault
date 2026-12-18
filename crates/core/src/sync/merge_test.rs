#![cfg(test)]

use proptest::prelude::*;

use super::merge::{conflicts, merge};
use crate::model::{Clock, Field, Hlc, Item, ItemId};

struct Replica {
    item: Item,
    clock: Clock,
}

impl Replica {
    fn new(device: &str, base: &Item) -> Self {
        let mut clock = Clock::new(device);
        for at in base.observed() {
            clock.observe(at);
        }
        Self {
            item: base.clone(),
            clock,
        }
    }

    fn edit(&mut self, now: u64, change: impl FnOnce(&mut Item)) {
        let before = self.item.clone();
        change(&mut self.item);
        let at = self.clock.tick(now);
        self.item.stamp(Some(&before), &at);
    }

    fn pull(&mut self, other: &Item) {
        for at in other.observed() {
            self.clock.observe(at);
        }
        self.item = merge(&self.item, other);
    }
}

fn base() -> Item {
    let mut item = Item::new(ItemId("i".into()), "login", "GitHub", 0);
    item.fields.insert("username".into(), Field::new("octo"));
    item.fields.insert("password".into(), Field::new("one"));
    item.fields.insert("notes".into(), Field::new(""));
    item.stamp(None, &Hlc::new(1, 0, "seed"));
    item
}

fn value(item: &Item, field: &str) -> Option<String> {
    item.fields.get(field).map(|f| f.value.expose().to_owned())
}

#[test]
fn edits_to_different_fields_both_survive() {
    let base = base();
    let mut mac = Replica::new("mac", &base);
    let mut phone = Replica::new("phone", &base);
    mac.edit(10, |i| set(i, "password", "two"));
    phone.edit(11, |i| set(i, "notes", "hi"));
    let merged = merge(&mac.item, &phone.item);
    assert_eq!(value(&merged, "password").as_deref(), Some("two"));
    assert_eq!(value(&merged, "notes").as_deref(), Some("hi"));
    assert_eq!(conflicts(&merged, "password").len(), 0);
}

#[test]
fn concurrent_edits_keep_the_loser_in_history() {
    let base = base();
    let mut mac = Replica::new("mac", &base);
    let mut phone = Replica::new("phone", &base);
    mac.edit(10, |i| set(i, "password", "from-mac"));
    phone.edit(12, |i| set(i, "password", "from-phone"));
    let merged = merge(&mac.item, &phone.item);
    assert_eq!(value(&merged, "password").as_deref(), Some("from-phone"));
    let kept: Vec<&str> = conflicts(&merged, "password")
        .iter()
        .map(|r| r.value.expose())
        .collect();
    assert_eq!(kept, ["from-mac"]);
}

#[test]
fn an_edit_that_saw_the_other_is_not_a_conflict() {
    let base = base();
    let mut mac = Replica::new("mac", &base);
    let mut phone = Replica::new("phone", &base);
    mac.edit(10, |i| set(i, "password", "two"));
    phone.pull(&mac.item);
    phone.edit(11, |i| set(i, "password", "three"));
    let merged = merge(&mac.item, &phone.item);
    assert_eq!(value(&merged, "password").as_deref(), Some("three"));
    assert_eq!(conflicts(&merged, "password").len(), 0);
}

#[test]
fn later_edit_beats_delete_and_later_delete_beats_edit() {
    let base = base();
    let mut mac = Replica::new("mac", &base);
    let mut phone = Replica::new("phone", &base);
    mac.edit(10, |i| drop(i.fields.remove("notes")));
    phone.edit(20, |i| set(i, "notes", "kept"));
    assert_eq!(
        value(&merge(&mac.item, &phone.item), "notes").as_deref(),
        Some("kept")
    );

    let mut mac = Replica::new("mac", &base);
    let mut phone = Replica::new("phone", &base);
    phone.edit(10, |i| set(i, "notes", "gone"));
    mac.edit(20, |i| drop(i.fields.remove("notes")));
    assert_eq!(value(&merge(&mac.item, &phone.item), "notes"), None);
}

#[test]
fn a_used_recovery_code_stays_used() {
    let mut base = base();
    let mut codes = Field::new(r#"[{"code":"aaaa","used":false},{"code":"bbbb","used":false}]"#);
    codes.kind = Some("recovery-codes".into());
    base.fields.insert("codes".into(), codes);
    base.stamp(None, &Hlc::new(2, 0, "seed"));
    let mut mac = Replica::new("mac", &base);
    let mut phone = Replica::new("phone", &base);
    mac.edit(10, |i| {
        set(
            i,
            "codes",
            r#"[{"code":"aaaa","used":true},{"code":"bbbb","used":false}]"#,
        );
    });
    phone.edit(11, |i| {
        set(
            i,
            "codes",
            r#"[{"code":"aaaa","used":false},{"code":"bbbb","used":true}]"#,
        );
    });
    let merged = merge(&mac.item, &phone.item);
    assert_eq!(
        value(&merged, "codes").as_deref(),
        Some(r#"[{"code":"aaaa","used":true},{"code":"bbbb","used":true}]"#)
    );
}

fn set(item: &mut Item, field: &str, to: &str) {
    let kind = item.fields.get(field).and_then(|f| f.kind.clone());
    let mut new = Field::new(to);
    new.kind = kind;
    item.fields.insert(field.into(), new);
}

#[derive(Debug, Clone)]
enum Op {
    Set(usize, u8),
    Label(usize, u8),
    Remove(usize),
    Pull(usize),
}

const FIELDS: [&str; 4] = ["username", "password", "notes", "extra"];

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (0..FIELDS.len(), 0u8..4).prop_map(|(f, v)| Op::Set(f, v)),
        (0..FIELDS.len(), 0u8..3).prop_map(|(f, v)| Op::Label(f, v)),
        (0..FIELDS.len()).prop_map(Op::Remove),
        (0usize..3).prop_map(Op::Pull),
    ]
}

fn run(script: &[(usize, Op, u64)]) -> Vec<Item> {
    let base = base();
    let mut replicas: Vec<Replica> = ["a", "b", "c"].iter().map(|d| Replica::new(d, &base)).collect();
    let mut now: u64 = 10;
    for (who, op, skew) in script {
        now += 1;
        let at = now.saturating_sub(*skew);
        match op {
            Op::Set(f, v) => replicas[*who].edit(at, |i| set(i, FIELDS[*f], &format!("v{v}"))),
            Op::Label(f, v) => replicas[*who].edit(at, |i| {
                if let Some(field) = i.fields.get_mut(FIELDS[*f]) {
                    field.label = Some(format!("l{v}"));
                }
            }),
            Op::Remove(f) => replicas[*who].edit(at, |i| drop(i.fields.remove(FIELDS[*f]))),
            Op::Pull(from) => {
                let other = replicas[*from].item.clone();
                replicas[*who].pull(&other);
            }
        }
    }
    replicas.into_iter().map(|r| r.item).collect()
}

proptest! {
    #[test]
    fn merge_is_a_semilattice(script in prop::collection::vec((0usize..3, op(), 0u64..5), 0..24)) {
        let items = run(&script);
        let (x, y, z) = (&items[0], &items[1], &items[2]);
        prop_assert_eq!(merge(x, y), merge(y, x));
        prop_assert_eq!(merge(&merge(x, y), z), merge(x, &merge(y, z)));
        let xx = merge(x, x);
        prop_assert_eq!(merge(&xx, &xx), xx.clone());
        prop_assert_eq!(merge(&xx, x), xx);
    }
}
