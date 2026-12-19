use crate::classify::{FieldHints, Guess, SURE, Source};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub field: usize,
    pub source: Source,
    pub before: Option<&'static str>,
    pub after: Option<&'static str>,
}

// 분류 결과를 고치는 쪽은 모두 이 판을 거친다. 사이트 규칙과 번들 사이트 파일이 정한 칸은 잠겨 휴리스틱이 덮지 못하고,
// 바뀐 것은 전부 기록돼 "왜 이 칸이 이렇게 채워졌나"를 나중에 볼 수 있다.
#[derive(Debug)]
pub struct Plan<'f, 'a> {
    fields: &'f [FieldHints<'a>],
    guesses: Vec<Option<Guess>>,
    locked: Vec<bool>,
    trace: Vec<Step>,
}

impl<'f, 'a> Plan<'f, 'a> {
    pub(crate) fn new(fields: &'f [FieldHints<'a>], guesses: Vec<Option<Guess>>) -> Self {
        let trace = guesses
            .iter()
            .enumerate()
            .filter_map(|(field, g)| {
                g.map(|g| Step {
                    field,
                    source: g.source,
                    before: None,
                    after: Some(g.kind),
                })
            })
            .collect();
        Self {
            fields,
            locked: vec![false; guesses.len()],
            guesses,
            trace,
        }
    }

    pub fn fields(&self) -> &'f [FieldHints<'a>] {
        self.fields
    }

    pub fn guess(&self, i: usize) -> Option<Guess> {
        self.guesses.get(i).copied().flatten()
    }

    pub fn is_locked(&self, i: usize) -> bool {
        self.locked.get(i).copied().unwrap_or(true)
    }

    pub fn set(&mut self, i: usize, by: &'static str, kind: &'static str) -> bool {
        if self.is_locked(i) {
            return false;
        }
        let before = self.guess(i);
        if before.is_some_and(|g| g.kind == kind) {
            return false;
        }
        self.write(
            i,
            Some(Guess {
                kind,
                score: before.map_or(SURE, |g| g.score.max(SURE)),
                source: Source::Heuristic(by),
            }),
        );
        true
    }

    pub(crate) fn lock(&mut self, i: usize, source: Source, kind: Option<&'static str>) {
        if i >= self.guesses.len() {
            return;
        }
        self.write(
            i,
            kind.map(|kind| Guess {
                kind,
                score: u32::MAX,
                source,
            }),
        );
        if kind.is_none() {
            self.trace.push(Step {
                field: i,
                source,
                before: None,
                after: None,
            });
        }
        self.locked[i] = true;
    }

    fn write(&mut self, i: usize, guess: Option<Guess>) {
        let before = self.guess(i).map(|g| g.kind);
        if let Some(g) = guess.filter(|g| Some(g.kind) != before) {
            self.trace.push(Step {
                field: i,
                source: g.source,
                before,
                after: Some(g.kind),
            });
        }
        self.guesses[i] = guess;
    }

    pub(crate) fn finish(self) -> (Vec<Option<Guess>>, Vec<Step>) {
        (self.guesses, self.trace)
    }
}

#[derive(Debug)]
pub struct Heuristic {
    pub id: &'static str,
    // 작은 것부터 돈다. 뒤에 도는 것이 앞의 결과를 보고 고친다.
    pub order: u16,
    pub run: fn(&mut Plan<'_, '_>),
}

include!(concat!(env!("OUT_DIR"), "/heuristics.rs"));

#[must_use]
pub fn all() -> Vec<&'static Heuristic> {
    let mut all = REGISTERED.to_vec();
    all.sort_by_key(|h| (h.order, h.id));
    all
}

pub(crate) fn run(plan: &mut Plan<'_, '_>) {
    for heuristic in all() {
        (heuristic.run)(plan);
    }
}

#[cfg(test)]
mod tests {
    use super::all;

    #[test]
    fn ids_and_orders_are_unique() {
        let all = all();
        let mut ids: Vec<&str> = all.iter().map(|h| h.id).collect();
        ids.dedup();
        let mut orders: Vec<u16> = all.iter().map(|h| h.order).collect();
        orders.dedup();
        assert_eq!((ids.len(), orders.len()), (all.len(), all.len()));
        assert_eq!(
            ids,
            [
                "split-boxes",
                "passwords",
                "resident-number",
                "username-before-password"
            ]
        );
    }
}
