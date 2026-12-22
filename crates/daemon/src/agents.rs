use std::collections::BTreeMap;

use serde::Serialize;
use vault_core::registry::Caller;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) struct Seen {
    pub name: String,
    pub first_ms: u64,
    pub last_ms: u64,
    pub calls: u64,
    pub last_op: String,
}

// 개발자 창의 "연결된 에이전트". 데몬이 켜진 동안만 기억하고 디스크에 남기지 않는다.
#[derive(Debug, Default)]
pub(crate) struct Agents {
    seen: BTreeMap<String, Seen>,
}

impl Agents {
    pub fn note(&mut self, caller: &Caller, op: &str, now_ms: u64) {
        let Caller::Agent { name } = caller else { return };
        let entry = self.seen.entry(name.clone()).or_insert_with(|| Seen {
            name: name.clone(),
            first_ms: now_ms,
            last_ms: now_ms,
            calls: 0,
            last_op: String::new(),
        });
        entry.last_ms = now_ms;
        entry.calls += 1;
        op.clone_into(&mut entry.last_op);
    }

    pub fn list(&self) -> Vec<&Seen> {
        let mut out: Vec<_> = self.seen.values().collect();
        out.sort_by_key(|a| std::cmp::Reverse(a.last_ms));
        out
    }
}
