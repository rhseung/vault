use super::{Heuristic, Plan};
use crate::classify::Source;

pub const HEURISTIC: Heuristic = Heuristic {
    id: "resident-number",
    order: 30,
    run,
};

// 주민등록번호는 앞 6자리 칸과 뒤 7자리 칸으로 나뉘고, 라벨은 앞 칸에만 붙는 경우가 많다.
fn run(plan: &mut Plan<'_, '_>) {
    let fields = plan.fields();
    for i in 0..fields.len() {
        let front = plan
            .guess(i)
            .is_some_and(|g| matches!(g.kind, "rrn-front" | "rrn-back" | "bday"));
        if !(front && fields[i].max_length == Some(6)) {
            continue;
        }
        plan.set(i, HEURISTIC.id, "rrn-front");
        if let Some(next) = fields.get(i + 1)
            && next.max_length.is_none_or(|n| n == 7 || n == 1)
            && plan.guess(i + 1).is_none_or(|g| {
                g.kind == "rrn-front" || g.kind == "current-password" || g.source != Source::Autocomplete
            })
        {
            plan.set(i + 1, HEURISTIC.id, "rrn-back");
        }
    }
}
