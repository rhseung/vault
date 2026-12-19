use super::{Heuristic, Plan};
use crate::classify::{SURE, Source};
use crate::split::{fits, max_parts};

pub const HEURISTIC: Heuristic = Heuristic {
    id: "split-boxes",
    order: 10,
    run,
};

// 한국 폼은 휴대폰(3칸), 카드(4칸), 생년월일(연·월·일), 이메일(아이디 @ 도메인)을 칸으로 나누고 라벨은 첫 칸에만 단다. 첫 칸 종류를 뒤따르는 짧은 칸에 이어 붙인다.
fn run(plan: &mut Plan<'_, '_>) {
    let fields = plan.fields();
    let mut i = 0;
    while i < fields.len() {
        let Some(kind) = plan.guess(i).map(|g| g.kind) else {
            i += 1;
            continue;
        };
        let Some(limit) = max_parts(kind) else {
            i += 1;
            continue;
        };
        if !fits(kind, &fields[i], true) {
            i += 1;
            continue;
        }
        let mut end = i + 1;
        while end < fields.len()
            && end - i < limit
            && fits(kind, &fields[end], false)
            && !plan.is_locked(end)
            && plan
                .guess(end)
                .is_none_or(|g| g.kind == kind || (g.source != Source::Autocomplete && g.score < SURE))
        {
            end += 1;
        }
        if end - i >= 2 {
            for slot in i + 1..end {
                plan.set(slot, HEURISTIC.id, kind);
            }
        }
        i = end;
    }
}
