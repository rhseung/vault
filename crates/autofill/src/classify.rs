use vault_core::registry::{self, FillKindSpec};

use crate::text;

#[derive(Debug, Default, Clone)]
pub struct FieldHints<'a> {
    pub autocomplete: Option<&'a str>,
    pub input_type: Option<&'a str>,
    pub name: Option<&'a str>,
    pub id: Option<&'a str>,
    pub label: Option<&'a str>,
    pub aria_label: Option<&'a str>,
    pub placeholder: Option<&'a str>,
    pub max_length: Option<u32>,
    pub class_name: Option<&'a str>,
    pub read_only: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Autocomplete,
    Type,
    Keyword,
    Context,
    Rule,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Guess {
    pub kind: &'static str,
    pub score: u32,
    pub source: Source,
}

const AUTOCOMPLETE: u32 = 100;
pub(crate) const SURE: u32 = 40;

// autocomplete 값 앞에는 section-*, shipping, billing, home 같은 범위 토큰이 붙는다. 종류는 마지막 토큰이다.
fn autocomplete_kind(hints: &FieldHints<'_>) -> Option<&'static str> {
    let token = hints.autocomplete?.split_whitespace().last()?;
    let token = match token.to_ascii_lowercase().as_str() {
        "tel-national" => "tel",
        "cc-exp-month" | "cc-exp-year" => "cc-exp",
        "cc-given-name" | "cc-family-name" => "cc-name",
        _ => token,
    };
    registry::fill_kinds()
        .iter()
        .find(|k| k.id.eq_ignore_ascii_case(token))
        .map(|k| k.id)
}

fn type_kind(hints: &FieldHints<'_>) -> Option<(&'static str, u32)> {
    match hints.input_type?.to_ascii_lowercase().as_str() {
        "password" => Some(("current-password", 30)),
        "email" => Some(("email", SURE)),
        "tel" => Some(("tel", 30)),
        _ => None,
    }
}

fn keyword_score(kind: &FillKindSpec, hints: &FieldHints<'_>) -> u32 {
    let sources: [(Option<&str>, u32, bool); 5] = [
        (hints.label, 40, false),
        (hints.aria_label, 35, false),
        (hints.placeholder, 30, false),
        (hints.name, 25, true),
        (hints.id, 25, true),
    ];
    let words: Vec<&str> = kind.ko.iter().chain(kind.en).copied().collect();
    let mut total = 0;
    for (text, weight, attribute) in sources {
        let Some(text) = text else { continue };
        let (spaced, compact) = (text::words(text), text::compact(text));
        let best = words
            .iter()
            .filter(|word| {
                let (w, c) = (text::words(word), text::compact(word));
                // 속성 이름은 낱말이 붙어 있어("postalcode") 공백을 뺀 형태끼리도 본다. 짧은 영어 낱말은 그러면 엉뚱한 데 걸리므로 낱말 경계로만 본다.
                contains_words(&spaced, &w) || (attribute && c.chars().count() >= 7 && compact.contains(&c))
            })
            .map(|word| u32::try_from(word.chars().count()).unwrap_or(u32::MAX))
            .max();
        if let Some(len) = best {
            total += weight + len.min(20) * 2;
        }
    }
    total
}

fn contains_words(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    if !needle.is_ascii() {
        return haystack.contains(needle);
    }
    haystack.match_indices(needle).any(|(i, _)| {
        let before = haystack[..i].chars().next_back();
        let after = haystack[i + needle.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

pub fn score(hints: &FieldHints<'_>) -> Vec<Guess> {
    if let Some(kind) = autocomplete_kind(hints) {
        return vec![Guess {
            kind,
            score: AUTOCOMPLETE,
            source: Source::Autocomplete,
        }];
    }
    let typed = type_kind(hints);
    let mut guesses: Vec<Guess> = registry::fill_kinds()
        .iter()
        .filter_map(|kind| {
            let keyword = keyword_score(kind, hints);
            let typed = typed.filter(|(id, _)| *id == kind.id).map_or(0, |(_, s)| s);
            let score = keyword + typed;
            (score > 0).then_some(Guess {
                kind: kind.id,
                score,
                source: if keyword >= typed {
                    Source::Keyword
                } else {
                    Source::Type
                },
            })
        })
        .collect();
    if matches!(
        hints.input_type.map(str::to_ascii_lowercase).as_deref(),
        Some("password")
    ) {
        guesses.retain(|g| is_secret(g.kind));
    }
    guesses.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.kind.cmp(b.kind)));
    guesses
}

pub fn classify(hints: &FieldHints<'_>) -> Option<&'static str> {
    score(hints).first().map(|g| g.kind)
}

fn is_secret(kind: &str) -> bool {
    matches!(
        kind,
        "current-password" | "new-password" | "one-time-code" | "cc-csc" | "rrn-back"
    )
}

pub(crate) fn is_password(hints: &FieldHints<'_>) -> bool {
    hints
        .input_type
        .is_some_and(|t| t.eq_ignore_ascii_case("password"))
}

pub fn classify_form(fields: &[FieldHints<'_>]) -> Vec<Option<Guess>> {
    let mut out: Vec<Option<Guess>> = fields.iter().map(|f| score(f).first().copied()).collect();
    crate::split::extend(fields, &mut out);
    passwords(fields, &mut out);
    resident_number(fields, &mut out);
    username_before_password(fields, &mut out);
    out
}

pub(crate) fn context(kind: &'static str) -> Guess {
    Guess {
        kind,
        score: SURE,
        source: Source::Context,
    }
}

// 비밀번호 칸 수로 로그인인지 가입·변경인지 가른다. 하나면 로그인, 둘이면 새 비밀번호와 확인, 셋이면 현재·새·확인이다.
fn passwords(fields: &[FieldHints<'_>], out: &mut [Option<Guess>]) {
    let slots: Vec<usize> = fields
        .iter()
        .enumerate()
        .filter(|(i, f)| {
            is_password(f)
                && out[*i].is_none_or(|g| {
                    g.source != Source::Autocomplete
                        && !matches!(g.kind, "one-time-code" | "rrn-back" | "cc-number")
                })
        })
        .map(|(i, _)| i)
        .collect();
    let says_current = |i: usize| mentions_current(&fields[i]);
    let plan: Vec<&'static str> = match slots.len() {
        1 => vec!["current-password"],
        2 if says_current(slots[0]) => vec!["current-password", "new-password"],
        2 => vec!["new-password", "new-password"],
        3 => vec!["current-password", "new-password", "new-password"],
        _ => return,
    };
    for (slot, kind) in slots.into_iter().zip(plan) {
        if out[slot].is_none_or(|g| g.kind != kind) {
            out[slot] = Some(context(kind));
        }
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

// 주민등록번호는 앞 6자리 칸과 뒤 7자리 칸으로 나뉘고, 라벨은 앞 칸에만 붙는 경우가 많다.
fn resident_number(fields: &[FieldHints<'_>], out: &mut [Option<Guess>]) {
    for i in 0..fields.len() {
        let front = out[i].is_some_and(|g| matches!(g.kind, "rrn-front" | "rrn-back" | "bday"));
        if !(front && fields[i].max_length == Some(6)) {
            continue;
        }
        out[i] = Some(Guess {
            kind: "rrn-front",
            score: out[i].map_or(SURE, |g| g.score.max(SURE)),
            source: out[i].map_or(Source::Context, |g| g.source),
        });
        if let Some(next) = fields.get(i + 1)
            && next.max_length.is_none_or(|n| n == 7 || n == 1)
            && out[i + 1].is_none_or(|g| {
                g.kind == "rrn-front" || g.kind == "current-password" || g.source != Source::Autocomplete
            })
        {
            out[i + 1] = Some(context("rrn-back"));
        }
    }
}

fn username_before_password(fields: &[FieldHints<'_>], out: &mut [Option<Guess>]) {
    let Some(first) = out
        .iter()
        .position(|g| g.is_some_and(|g| g.kind == "current-password"))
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
    if out[prev].is_none_or(|g| g.score < SURE && g.kind != "email") {
        out[prev] = Some(context("username"));
    }
}

#[cfg(test)]
mod tests {
    use super::{FieldHints, Source, classify, classify_form};

    fn kinds(fields: &[FieldHints<'_>]) -> Vec<Option<&'static str>> {
        classify_form(fields)
            .into_iter()
            .map(|g| g.map(|g| g.kind))
            .collect()
    }

    #[test]
    fn prefers_the_autocomplete_token() {
        let hints = FieldHints {
            autocomplete: Some("section-login current-password"),
            label: Some("이메일"),
            ..FieldHints::default()
        };
        assert_eq!(classify(&hints), Some("current-password"));
        let shipping = FieldHints {
            autocomplete: Some("shipping postal-code"),
            ..FieldHints::default()
        };
        assert_eq!(classify(&shipping), Some("postal-code"));
    }

    #[test]
    fn falls_back_to_the_longest_keyword() {
        let hints = FieldHints {
            label: Some("새 비밀번호"),
            ..FieldHints::default()
        };
        assert_eq!(classify(&hints), Some("new-password"));
    }

    #[test]
    fn reads_attribute_names() {
        let zip = FieldHints {
            name: Some("zipCode"),
            ..FieldHints::default()
        };
        assert_eq!(classify(&zip), Some("postal-code"));
        let postal = FieldHints {
            id: Some("billing_postalcode"),
            ..FieldHints::default()
        };
        assert_eq!(classify(&postal), Some("postal-code"));
        let student = FieldHints {
            placeholder: Some("학번을 입력하세요"),
            ..FieldHints::default()
        };
        assert_eq!(classify(&student), Some("student-id"));
    }

    #[test]
    fn short_english_words_need_word_boundaries() {
        let hints = FieldHints {
            name: Some("statement"),
            ..FieldHints::default()
        };
        assert_eq!(classify(&hints), None);
    }

    #[test]
    fn agreeing_sources_add_up() {
        let hints = FieldHints {
            input_type: Some("email"),
            name: Some("email"),
            label: Some("아이디"),
            ..FieldHints::default()
        };
        assert_eq!(classify(&hints), Some("email"));
    }

    #[test]
    fn a_login_form_has_one_password() {
        let fields = [
            FieldHints {
                input_type: Some("text"),
                name: Some("loginField"),
                ..FieldHints::default()
            },
            FieldHints {
                input_type: Some("password"),
                name: Some("pw"),
                ..FieldHints::default()
            },
        ];
        assert_eq!(kinds(&fields), [Some("username"), Some("current-password")]);
    }

    #[test]
    fn a_signup_form_has_a_new_password_and_its_confirmation() {
        let fields = [
            FieldHints {
                input_type: Some("email"),
                label: Some("이메일"),
                ..FieldHints::default()
            },
            FieldHints {
                input_type: Some("password"),
                label: Some("비밀번호"),
                ..FieldHints::default()
            },
            FieldHints {
                input_type: Some("password"),
                label: Some("비밀번호 확인"),
                ..FieldHints::default()
            },
        ];
        assert_eq!(
            kinds(&fields),
            [Some("email"), Some("new-password"), Some("new-password")]
        );
    }

    #[test]
    fn a_change_form_has_current_then_new() {
        let fields = [
            FieldHints {
                input_type: Some("password"),
                label: Some("현재 비밀번호"),
                ..FieldHints::default()
            },
            FieldHints {
                input_type: Some("password"),
                label: Some("새 비밀번호"),
                ..FieldHints::default()
            },
            FieldHints {
                input_type: Some("password"),
                label: Some("새 비밀번호 확인"),
                ..FieldHints::default()
            },
        ];
        assert_eq!(
            kinds(&fields),
            [
                Some("current-password"),
                Some("new-password"),
                Some("new-password")
            ]
        );
    }

    #[test]
    fn a_resident_number_splits_into_six_and_seven_digits() {
        let fields = [
            FieldHints {
                label: Some("주민등록번호"),
                max_length: Some(6),
                ..FieldHints::default()
            },
            FieldHints {
                input_type: Some("password"),
                max_length: Some(7),
                ..FieldHints::default()
            },
        ];
        let guesses = classify_form(&fields);
        assert_eq!(guesses[0].map(|g| g.kind), Some("rrn-front"));
        assert_eq!(
            guesses[1].map(|g| (g.kind, g.source)),
            Some(("rrn-back", Source::Context))
        );
    }
}
