use vault_core::registry;

use crate::text;

#[derive(Debug, Clone, Copy)]
pub struct ItemField<'a> {
    pub id: &'a str,
    pub fill: Option<&'a str>,
    pub label: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Confidence {
    Exact,
    Guess,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Candidate<'a> {
    pub field: &'a str,
    pub confidence: Confidence,
    pub similarity: f32,
}

const GUESS: f32 = 0.6;

// 채울 종류가 같은 필드는 바로 넣는다. 종류가 없는 사용자 정의 필드는 라벨이 비슷해도 제안만 한다(자동으로 넣지 않는다).
pub fn candidates<'a>(
    kind: Option<&str>,
    page_label: Option<&str>,
    fields: &[ItemField<'a>],
) -> Vec<Candidate<'a>> {
    let keywords: Vec<&str> = kind
        .and_then(|kind| registry::fill_kinds().iter().find(|k| k.id == kind))
        .map_or_default(|k| k.ko.iter().chain(k.en).copied().collect());
    let mut out: Vec<Candidate<'a>> = fields
        .iter()
        .filter_map(|field| {
            if let (Some(want), Some(fill)) = (kind, field.fill) {
                return (want == fill).then_some(Candidate {
                    field: field.id,
                    confidence: Confidence::Exact,
                    similarity: 1.0,
                });
            }
            if kind.is_some() && field.fill.is_some() {
                return None;
            }
            let by_kind = keywords
                .iter()
                .map(|word| text::similarity(word, field.label))
                .fold(0.0_f32, f32::max);
            let by_label = page_label.map_or(0.0, |label| text::similarity(label, field.label));
            let similarity = by_kind.max(by_label);
            (similarity >= GUESS).then_some(Candidate {
                field: field.id,
                confidence: Confidence::Guess,
                similarity,
            })
        })
        .collect();
    out.sort_by(|a, b| {
        a.confidence
            .cmp(&b.confidence)
            .then_with(|| b.similarity.total_cmp(&a.similarity))
    });
    out
}

// 필드를 만들며 라벨을 쓰면 채울 종류를 추천한다. 확신할 때만 고르고, 아니면 None(라벨로 찾기)이다.
pub fn suggest_fill(label: &str) -> Option<&'static str> {
    let label = text::compact(label);
    if label.is_empty() {
        return None;
    }
    registry::fill_kinds()
        .iter()
        .flat_map(|kind| {
            kind.ko
                .iter()
                .chain(kind.en)
                .map(move |word| (kind.id, text::compact(word)))
        })
        .filter(|(_, word)| *word == label || (word.chars().count() >= 2 && label.contains(word.as_str())))
        .max_by_key(|(_, word)| word.chars().count())
        .map(|(id, _)| id)
}

#[cfg(test)]
mod tests {
    use super::{Confidence, ItemField, candidates, suggest_fill};

    const FIELDS: [ItemField<'static>; 4] = [
        ItemField {
            id: "username",
            fill: Some("username"),
            label: "아이디",
        },
        ItemField {
            id: "f1",
            fill: Some("student-id"),
            label: "학교 번호",
        },
        ItemField {
            id: "f2",
            fill: None,
            label: "학번(Student ID)",
        },
        ItemField {
            id: "f3",
            fill: None,
            label: "도서관 카드",
        },
    ];

    #[test]
    fn a_chosen_fill_kind_is_exact() {
        let found = candidates(Some("student-id"), None, &FIELDS);
        assert_eq!(found[0].field, "f1");
        assert_eq!(found[0].confidence, Confidence::Exact);
    }

    #[test]
    fn a_similar_label_is_only_a_guess() {
        let found = candidates(Some("student-id"), None, &FIELDS);
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].field, "f2");
        assert_eq!(found[1].confidence, Confidence::Guess);
    }

    #[test]
    fn an_unclassified_page_field_matches_by_its_label() {
        let found = candidates(None, Some("도서관 카드 번호"), &FIELDS);
        assert_eq!(found.iter().map(|c| c.field).collect::<Vec<_>>(), ["f3"]);
    }

    #[test]
    fn suggests_a_fill_kind_while_typing_a_label() {
        assert_eq!(suggest_fill("우편번호"), Some("postal-code"));
        assert_eq!(suggest_fill("학번"), Some("student-id"));
        assert_eq!(suggest_fill("좋아하는 색"), None);
    }
}
