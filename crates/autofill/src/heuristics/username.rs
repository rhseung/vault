use super::{Heuristic, Plan};
use crate::classify::{SURE, is_password};

pub const HEURISTIC: Heuristic = Heuristic {
    id: "username-before-password",
    order: 40,
    run,
};

fn run(plan: &mut Plan<'_, '_>) {
    let fields = plan.fields();
    let Some(first) =
        (0..fields.len()).find(|&i| plan.guess(i).is_some_and(|g| g.kind == "current-password"))
    else {
        return;
    };
    let Some(prev) = (0..first).rev().find(|&i| {
        !is_password(&fields[i])
            && fields[i]
                .input_type
                .is_none_or(|t| matches!(t.to_ascii_lowercase().as_str(), "text" | "email" | "tel" | ""))
    }) else {
        return;
    };
    if plan
        .guess(prev)
        .is_none_or(|g| g.score < SURE && g.kind != "email")
    {
        plan.set(prev, HEURISTIC.id, "username");
    }
}
