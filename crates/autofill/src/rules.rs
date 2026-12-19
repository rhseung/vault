use vault_core::autofill::rule::{SiteRule, Target};
use vault_core::registry;

use crate::classify::{FieldHints, Guess, Source};
use crate::text;

// 숫자가 길게 이어진 id는 페이지를 열 때마다 새로 만드는 값이라 칸을 다시 찾는 데 쓸 수 없다.
fn stable(raw: &str) -> bool {
    let mut run = 0;
    for c in raw.chars() {
        run = if c.is_ascii_digit() { run + 1 } else { 0 };
        if run >= 5 {
            return false;
        }
    }
    !raw.trim().is_empty()
}

#[must_use]
pub fn signature(hints: &FieldHints<'_>) -> Option<String> {
    let attributes = [("id", hints.id), ("name", hints.name)];
    let texts = [
        ("label", hints.label),
        ("aria", hints.aria_label),
        ("placeholder", hints.placeholder),
    ];
    attributes
        .into_iter()
        .find_map(|(tag, v)| v.filter(|v| stable(v)).map(|v| format!("{tag}:{}", v.trim())))
        .or_else(|| {
            texts.into_iter().find_map(|(tag, v)| {
                v.map(text::words)
                    .filter(|v| !v.is_empty())
                    .map(|v| format!("{tag}:{v}"))
            })
        })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Learned<'r> {
    Never,
    Kind(&'static str),
    Field(&'r SiteRule),
}

#[must_use]
pub fn lookup<'r>(host: &str, fields: &[FieldHints<'_>], rules: &'r [SiteRule]) -> Vec<Option<Learned<'r>>> {
    let host = host.trim().trim_end_matches('.').to_lowercase();
    fields
        .iter()
        .map(|f| {
            let signature = signature(f)?;
            let rule = rules
                .iter()
                .find(|r| r.host == host && r.signature == signature)?;
            match &rule.target {
                Target::Never => Some(Learned::Never),
                Target::Kind { kind } => registry::fill_kinds()
                    .iter()
                    .find(|k| k.id == kind)
                    .map(|k| Learned::Kind(k.id)),
                Target::Field { .. } => Some(Learned::Field(rule)),
            }
        })
        .collect()
}

// 사이트 규칙은 사용자가 직접 고른 것이라 분류 결과보다 앞선다.
pub fn apply(guesses: &mut [Option<Guess>], learned: &[Option<Learned<'_>>]) {
    for (guess, learned) in guesses.iter_mut().zip(learned) {
        match learned {
            Some(Learned::Never) => *guess = None,
            Some(Learned::Kind(kind)) => {
                *guess = Some(Guess {
                    kind,
                    score: u32::MAX,
                    source: Source::Rule,
                });
            }
            Some(Learned::Field(_)) | None => {}
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picked {
    // 팔레트나 인라인 메뉴에서 필드를 직접 골라 넣었다.
    ByHand,
    // 라벨로 추측한 "혹시 이것?" 후보를 골랐다.
    Guessed,
    // 확실한 후보를 골랐다.
    Sure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Learn {
    Save,
    Ask,
    Nothing,
}

#[must_use]
pub fn after_fill(picked: Picked, already: Option<&Learned<'_>>) -> Learn {
    match (picked, already) {
        (_, Some(Learned::Kind(_) | Learned::Field(_))) | (Picked::Sure, _) => Learn::Nothing,
        (Picked::ByHand, _) => Learn::Save,
        (Picked::Guessed, _) => Learn::Ask,
    }
}

#[cfg(test)]
mod tests {
    use vault_core::autofill::rule::{SiteRule, Target};
    use vault_core::model::ItemId;

    use super::{Learn, Learned, Picked, after_fill, apply, lookup, signature};
    use crate::classify::{FieldHints, Source, classify_form};

    fn rule(signature: &str, target: Target) -> SiteRule {
        SiteRule {
            host: "portal.example".into(),
            signature: signature.into(),
            target,
        }
    }

    #[test]
    fn signatures_skip_generated_ids() {
        let generated = FieldHints {
            id: Some("input_1734567890"),
            name: Some("stdNo"),
            ..FieldHints::default()
        };
        assert_eq!(signature(&generated).as_deref(), Some("name:stdNo"));
        let labelled = FieldHints {
            label: Some("학번 (Student ID)"),
            ..FieldHints::default()
        };
        assert_eq!(signature(&labelled).as_deref(), Some("label:학번 student id"));
        assert_eq!(signature(&FieldHints::default()), None);
    }

    #[test]
    fn rules_win_over_guesses() {
        let fields = [
            FieldHints {
                name: Some("stdNo"),
                label: Some("번호"),
                ..FieldHints::default()
            },
            FieldHints {
                name: Some("email"),
                input_type: Some("email"),
                ..FieldHints::default()
            },
            FieldHints {
                name: Some("nick"),
                ..FieldHints::default()
            },
        ];
        let rules = [
            rule(
                "name:stdNo",
                Target::Kind {
                    kind: "student-id".into(),
                },
            ),
            rule("name:email", Target::Never),
            rule(
                "name:nick",
                Target::Field {
                    item: ItemId("a".into()),
                    field: "nickname".into(),
                },
            ),
        ];
        let learned = lookup("Portal.example.", &fields, &rules);
        let mut guesses = classify_form(&fields);
        apply(&mut guesses, &learned);
        assert_eq!(
            guesses[0].map(|g| (g.kind, g.source)),
            Some(("student-id", Source::Rule))
        );
        assert_eq!(guesses[1], None);
        assert!(matches!(learned[2], Some(Learned::Field(r)) if r.signature == "name:nick"));
    }

    #[test]
    fn saves_hand_picks_and_asks_about_guesses() {
        assert_eq!(after_fill(Picked::ByHand, None), Learn::Save);
        assert_eq!(after_fill(Picked::ByHand, Some(&Learned::Never)), Learn::Save);
        assert_eq!(after_fill(Picked::Guessed, None), Learn::Ask);
        assert_eq!(after_fill(Picked::Sure, None), Learn::Nothing);
        assert_eq!(
            after_fill(Picked::ByHand, Some(&Learned::Kind("student-id"))),
            Learn::Nothing
        );
    }
}
