use super::{Heuristic, Plan};
use crate::classify::{FieldHints, Source, contains_words, is_password};
use crate::text;

pub const HEURISTIC: Heuristic = Heuristic {
    id: "passwords",
    order: 20,
    run,
};

// 비밀번호 칸 수로 로그인인지 가입·변경인지 가른다. 하나면 로그인, 둘이면 새 비밀번호와 확인, 셋이면 현재·새·확인이다.
fn run(plan: &mut Plan<'_, '_>) {
    let fields = plan.fields();
    let slots: Vec<usize> = fields
        .iter()
        .enumerate()
        .filter(|(i, f)| {
            is_password(f)
                && !plan.is_locked(*i)
                // 카드 뒷자리, CVC, 주민번호 뒷자리, 인증 번호도 type=password라 비밀번호 종류로 본 칸만 센다.
                && plan.guess(*i).is_none_or(|g| {
                    g.source != Source::Autocomplete && matches!(g.kind, "current-password" | "new-password")
                })
        })
        .map(|(i, _)| i)
        .collect();
    let says_current = |i: usize| mentions_current(&fields[i]);
    let kinds: Vec<&'static str> = match slots.len() {
        1 => vec!["current-password"],
        2 if says_current(slots[0]) => vec!["current-password", "new-password"],
        2 => vec!["new-password", "new-password"],
        3 => vec!["current-password", "new-password", "new-password"],
        _ => return,
    };
    for (slot, kind) in slots.into_iter().zip(kinds) {
        plan.set(slot, HEURISTIC.id, kind);
    }
}

fn mentions_current(hints: &FieldHints<'_>) -> bool {
    [
        hints.label,
        hints.aria_label,
        hints.placeholder,
        hints.name,
        hints.id,
    ]
    .into_iter()
    .flatten()
    .map(text::words)
    .any(|t| {
        ["현재", "기존", "current", "old"]
            .iter()
            .any(|w| contains_words(&t, w))
    })
}
