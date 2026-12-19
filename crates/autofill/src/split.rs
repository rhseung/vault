use crate::choose::{self, Choice};
use crate::classify::{FieldHints, Guess, SURE, Source, context};
use crate::text;

#[derive(Debug, Clone, Copy, Default)]
pub struct Slot<'a> {
    pub max_length: Option<u32>,
    pub options: &'a [Choice<'a>],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fill {
    Text(String),
    Pick(usize),
    Skip,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub kind: &'static str,
    pub fields: Vec<usize>,
}

fn max_parts(kind: &str) -> Option<usize> {
    match kind {
        "tel" | "bday" | "email" => Some(3),
        "cc-number" | "license-number" => Some(4),
        "cc-exp" => Some(2),
        _ => None,
    }
}

fn is_select(hints: &FieldHints<'_>) -> bool {
    hints
        .input_type
        .is_some_and(|t| t.to_ascii_lowercase().starts_with("select"))
}

fn short(hints: &FieldHints<'_>, limit: u32) -> bool {
    is_select(hints) || hints.max_length.is_some_and(|n| n <= limit)
}

fn mentions_domain(hints: &FieldHints<'_>) -> bool {
    [
        hints.name,
        hints.id,
        hints.label,
        hints.placeholder,
        hints.aria_label,
    ]
    .into_iter()
    .flatten()
    .map(text::compact)
    .any(|t| {
        ["domain", "도메인", "email", "메일"]
            .iter()
            .any(|w| t.contains(w))
    })
}

fn fits(kind: &str, hints: &FieldHints<'_>, first: bool) -> bool {
    match kind {
        "tel" => short(hints, 4),
        "cc-number" | "license-number" => short(hints, 6),
        "bday" => short(hints, if first { 4 } else { 2 }),
        "cc-exp" => short(hints, if first { 2 } else { 4 }),
        "email" => first || is_select(hints) || mentions_domain(hints),
        _ => false,
    }
}

// 한국 폼은 휴대폰(3칸), 카드(4칸), 생년월일(연·월·일), 이메일(아이디 @ 도메인)을 칸으로 나누고 라벨은 첫 칸에만 단다. 첫 칸 종류를 뒤따르는 짧은 칸에 이어 붙인다.
pub(crate) fn extend(fields: &[FieldHints<'_>], out: &mut [Option<Guess>]) {
    let mut i = 0;
    while i < fields.len() {
        let Some(kind) = out[i].map(|g| g.kind) else {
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
            && out[end].is_none_or(|g| g.kind == kind || (g.source != Source::Autocomplete && g.score < SURE))
        {
            end += 1;
        }
        if end - i >= 2 {
            for slot in out.iter_mut().take(end).skip(i + 1) {
                if slot.is_none_or(|g| g.kind != kind) {
                    *slot = Some(context(kind));
                }
            }
        }
        i = end;
    }
}

#[must_use]
pub fn groups(fields: &[FieldHints<'_>], guesses: &[Option<Guess>]) -> Vec<Group> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < guesses.len() {
        let Some(kind) = guesses[i].map(|g| g.kind).filter(|k| max_parts(k).is_some()) else {
            i += 1;
            continue;
        };
        let limit = max_parts(kind).unwrap_or(1);
        let mut end = i + 1;
        while end < guesses.len()
            && end - i < limit
            && guesses[end].is_some_and(|g| g.kind == kind)
            && fits(kind, &fields[end], false)
        {
            end += 1;
        }
        if end - i >= 2 && fits(kind, &fields[i], true) {
            out.push(Group {
                kind,
                fields: (i..end).collect(),
            });
        }
        i = end;
    }
    out
}

fn digits(raw: &str) -> String {
    raw.chars().filter(char::is_ascii_digit).collect()
}

fn numbers(raw: &str) -> Vec<u32> {
    raw.split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect()
}

fn cut(source: &str, lengths: &[usize]) -> Option<Vec<String>> {
    if lengths.iter().sum::<usize>() != source.len() {
        return None;
    }
    let mut rest = source;
    let mut out = Vec::with_capacity(lengths.len());
    for &n in lengths {
        let (head, tail) = rest.split_at(n);
        out.push(head.to_owned());
        rest = tail;
    }
    Some(out)
}

fn by_max_length(source: &str, slots: &[Slot<'_>]) -> Option<Vec<String>> {
    let lengths: Option<Vec<usize>> = slots
        .iter()
        .map(|s| s.max_length.and_then(|n| usize::try_from(n).ok()))
        .collect();
    cut(source, &lengths?)
}

fn digit_fills(pieces: Vec<String>, slots: &[Slot<'_>]) -> Option<Vec<Fill>> {
    if pieces.len() != slots.len() {
        return None;
    }
    pieces
        .into_iter()
        .zip(slots)
        .map(|(piece, slot)| {
            if slot.options.is_empty() {
                Some(Fill::Text(piece))
            } else {
                choose::digits_option(&piece, slot.options).map(Fill::Pick)
            }
        })
        .collect()
}

fn tel(value: &str, slots: &[Slot<'_>]) -> Option<Vec<Fill>> {
    let mut d = digits(value);
    if value.trim_start().starts_with('+') && d.starts_with("82") {
        d = format!("0{}", &d[2..]);
    }
    if !(9..=11).contains(&d.len()) {
        return None;
    }
    let head = if d.starts_with("02") { 2 } else { 3 };
    let mut pieces = cut(&d, &[head, d.len() - head - 4, 4])?;
    if slots.len() == 2 {
        let tail = pieces.split_off(1).concat();
        pieces.push(tail);
    }
    digit_fills(pieces, slots)
}

fn card(value: &str, slots: &[Slot<'_>]) -> Option<Vec<Fill>> {
    let d = digits(value);
    let pieces = by_max_length(&d, slots).or_else(|| match (d.len(), slots.len()) {
        (16, 4) => cut(&d, &[4, 4, 4, 4]),
        (15, 3) => cut(&d, &[4, 6, 5]),
        (14, 3) => cut(&d, &[4, 6, 4]),
        _ => None,
    })?;
    digit_fills(pieces, slots)
}

// "서울 12-345678-90"처럼 지역 이름으로 시작하는 옛 면허 번호는 지역 코드로 바꿔 열두 자리로 맞춘다.
fn license(value: &str, slots: &[Slot<'_>]) -> Option<Vec<Fill>> {
    let region: String = value
        .trim()
        .chars()
        .take_while(|c| !c.is_ascii_digit() && !c.is_whitespace() && *c != '-')
        .collect();
    let d = if region.is_empty() {
        digits(value)
    } else {
        format!("{}{}", choose::region_code(&region)?, digits(value))
    };
    if d.len() != 12 {
        return None;
    }
    let pieces = by_max_length(&d, slots).or_else(|| match slots.len() {
        4 => cut(&d, &[2, 2, 6, 2]),
        3 => cut(&d, &[2, 2, 8]),
        _ => None,
    })?;
    pieces
        .into_iter()
        .zip(slots)
        .enumerate()
        .map(|(i, (piece, slot))| {
            if slot.options.is_empty() {
                Some(Fill::Text(piece))
            } else if i == 0 {
                choose::license_region(&piece, slot.options).map(Fill::Pick)
            } else {
                choose::digits_option(&piece, slot.options).map(Fill::Pick)
            }
        })
        .collect()
}

fn year_fill(year: u32, slot: &Slot<'_>) -> Option<Fill> {
    if !slot.options.is_empty() {
        return choose::number_option(year, slot.options)
            .or_else(|| choose::number_option(year % 100, slot.options))
            .map(Fill::Pick);
    }
    Some(Fill::Text(if slot.max_length == Some(2) {
        format!("{:02}", year % 100)
    } else {
        year.to_string()
    }))
}

fn two_digits(n: u32, slot: &Slot<'_>) -> Option<Fill> {
    if !slot.options.is_empty() {
        return choose::number_option(n, slot.options).map(Fill::Pick);
    }
    Some(Fill::Text(if slot.max_length == Some(1) {
        n.to_string()
    } else {
        format!("{n:02}")
    }))
}

fn full_year(y: u32) -> u32 {
    if y < 100 { 2000 + y } else { y }
}

fn bday(value: &str, slots: &[Slot<'_>]) -> Option<Vec<Fill>> {
    let parts = numbers(value);
    let (y, m, d) = match parts.as_slice() {
        [y, m, d] if *y >= 1000 => (*y, *m, *d),
        [n] if digits(value).len() == 8 => (n / 10_000, n / 100 % 100, n % 100),
        _ => return None,
    };
    if slots.len() != 3 || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(vec![
        year_fill(y, &slots[0])?,
        two_digits(m, &slots[1])?,
        two_digits(d, &slots[2])?,
    ])
}

fn expiry(value: &str, slots: &[Slot<'_>]) -> Option<Vec<Fill>> {
    let (m, y) = match numbers(value).as_slice() {
        [a, b] if *a > 12 => (*b, full_year(*a)),
        [a, b] => (*a, full_year(*b)),
        _ => return None,
    };
    if slots.len() != 2 || !(1..=12).contains(&m) {
        return None;
    }
    let year = &slots[1];
    let year = if year.options.is_empty() && year.max_length != Some(4) {
        Fill::Text(format!("{:02}", y % 100))
    } else {
        year_fill(y, year)?
    };
    Some(vec![two_digits(m, &slots[0])?, year])
}

// 도메인 드롭다운에 없는 주소면 "직접 입력"을 고르고 옆 칸에 도메인을 쓴다.
fn email(value: &str, slots: &[Slot<'_>]) -> Option<Vec<Fill>> {
    let (local, domain) = value.trim().split_once('@')?;
    if slots.len() < 2 {
        return None;
    }
    let listed = slots
        .iter()
        .skip(1)
        .find(|s| !s.options.is_empty())
        .and_then(|s| choose::text_option(domain, s.options));
    let mut out = vec![Fill::Text(local.to_owned())];
    for slot in &slots[1..] {
        out.push(match (slot.options.is_empty(), listed) {
            (false, Some(i)) => Fill::Pick(i),
            (false, None) => choose::direct_entry(slot.options).map_or(Fill::Skip, Fill::Pick),
            (true, Some(_)) => Fill::Skip,
            (true, None) => Fill::Text(domain.to_owned()),
        });
    }
    Some(out)
}

#[must_use]
pub fn parts(kind: &str, value: &str, slots: &[Slot<'_>]) -> Option<Vec<Fill>> {
    match kind {
        "tel" => tel(value, slots),
        "cc-number" => card(value, slots),
        "license-number" => license(value, slots),
        "bday" => bday(value, slots),
        "cc-exp" => expiry(value, slots),
        "email" => email(value, slots),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Fill, Group, Slot, groups, parts};
    use crate::choose::Choice;
    use crate::classify::{FieldHints, classify_form};

    fn text(n: u32) -> Slot<'static> {
        Slot {
            max_length: Some(n),
            options: &[],
        }
    }

    fn t(s: &str) -> Fill {
        Fill::Text(s.to_owned())
    }

    fn short(n: u32) -> FieldHints<'static> {
        FieldHints {
            input_type: Some("text"),
            max_length: Some(n),
            ..FieldHints::default()
        }
    }

    fn select() -> FieldHints<'static> {
        FieldHints {
            input_type: Some("select-one"),
            ..FieldHints::default()
        }
    }

    fn found(fields: &[FieldHints<'_>]) -> Vec<Group> {
        groups(fields, &classify_form(fields))
    }

    #[test]
    fn a_phone_number_in_three_boxes() {
        let fields = [
            FieldHints {
                label: Some("휴대폰 번호"),
                ..select()
            },
            short(4),
            short(4),
            FieldHints {
                label: Some("이메일"),
                ..FieldHints::default()
            },
        ];
        assert_eq!(
            found(&fields),
            [Group {
                kind: "tel",
                fields: vec![0, 1, 2]
            }]
        );
        let prefixes = [
            Choice {
                value: "010",
                text: "010",
            },
            Choice {
                value: "011",
                text: "011",
            },
        ];
        let slots = [
            Slot {
                max_length: None,
                options: &prefixes,
            },
            text(4),
            text(4),
        ];
        assert_eq!(
            parts("tel", "010-1234-5678", &slots),
            Some(vec![Fill::Pick(0), t("1234"), t("5678")])
        );
        assert_eq!(
            parts("tel", "+82 10 1234 5678", &[text(3), text(4), text(4)]),
            Some(vec![t("010"), t("1234"), t("5678")])
        );
        assert_eq!(
            parts("tel", "02-123-4567", &[text(3), text(4), text(4)]),
            Some(vec![t("02"), t("123"), t("4567")])
        );
    }

    #[test]
    fn a_card_number_in_four_boxes() {
        let fields = [
            FieldHints {
                label: Some("카드 번호"),
                ..short(4)
            },
            short(4),
            FieldHints {
                input_type: Some("password"),
                max_length: Some(4),
                ..FieldHints::default()
            },
            FieldHints {
                input_type: Some("password"),
                max_length: Some(4),
                ..FieldHints::default()
            },
        ];
        assert_eq!(
            found(&fields),
            [Group {
                kind: "cc-number",
                fields: vec![0, 1, 2, 3]
            }]
        );
        assert_eq!(
            parts(
                "cc-number",
                "4111 1111 1111 1234",
                &[text(4), text(4), text(4), text(4)]
            ),
            Some(vec![t("4111"), t("1111"), t("1111"), t("1234")])
        );
        assert_eq!(
            parts("cc-number", "3782-822463-10005", &[Slot::default(); 3]),
            Some(vec![t("3782"), t("822463"), t("10005")])
        );
    }

    #[test]
    fn a_long_single_box_stays_whole() {
        let fields = [
            FieldHints {
                label: Some("휴대폰 번호"),
                max_length: Some(13),
                ..FieldHints::default()
            },
            short(4),
        ];
        assert_eq!(found(&fields), []);
    }

    #[test]
    fn a_birthday_in_three_dropdowns() {
        let fields = [
            FieldHints {
                label: Some("생년월일"),
                ..select()
            },
            select(),
            select(),
        ];
        assert_eq!(
            found(&fields),
            [Group {
                kind: "bday",
                fields: vec![0, 1, 2]
            }]
        );
        let years = [
            Choice {
                value: "2000",
                text: "2000년",
            },
            Choice {
                value: "1999",
                text: "1999년",
            },
        ];
        let months = [Choice {
            value: "3",
            text: "3월",
        }];
        let days = [Choice {
            value: "07",
            text: "7일",
        }];
        let slots = [
            Slot {
                max_length: None,
                options: &years,
            },
            Slot {
                max_length: None,
                options: &months,
            },
            Slot {
                max_length: None,
                options: &days,
            },
        ];
        assert_eq!(
            parts("bday", "1999-03-07", &slots),
            Some(vec![Fill::Pick(1), Fill::Pick(0), Fill::Pick(0)])
        );
        assert_eq!(
            parts("bday", "19990307", &[text(4), text(2), text(2)]),
            Some(vec![t("1999"), t("03"), t("07")])
        );
    }

    #[test]
    fn an_email_with_a_domain_dropdown() {
        let fields = [
            FieldHints {
                label: Some("이메일"),
                name: Some("email1"),
                ..FieldHints::default()
            },
            FieldHints {
                name: Some("email2"),
                ..FieldHints::default()
            },
            FieldHints {
                name: Some("emailDomain"),
                ..select()
            },
        ];
        assert_eq!(
            found(&fields),
            [Group {
                kind: "email",
                fields: vec![0, 1, 2]
            }]
        );
        let domains = [
            Choice {
                value: "",
                text: "직접 입력",
            },
            Choice {
                value: "naver.com",
                text: "naver.com",
            },
        ];
        let slots = [
            Slot::default(),
            Slot::default(),
            Slot {
                max_length: None,
                options: &domains,
            },
        ];
        assert_eq!(
            parts("email", "me@naver.com", &slots),
            Some(vec![t("me"), Fill::Skip, Fill::Pick(1)])
        );
        assert_eq!(
            parts("email", "me@rhseung.me", &slots),
            Some(vec![t("me"), t("rhseung.me"), Fill::Pick(0)])
        );
    }

    #[test]
    fn a_license_number_with_a_region_dropdown() {
        let regions = [
            Choice {
                value: "",
                text: "지역",
            },
            Choice {
                value: "11",
                text: "서울",
            },
        ];
        let slots = [
            Slot {
                max_length: None,
                options: &regions,
            },
            text(2),
            text(6),
            text(2),
        ];
        let expected = Some(vec![Fill::Pick(1), t("12"), t("345678"), t("90")]);
        assert_eq!(parts("license-number", "11-12-345678-90", &slots), expected);
        assert_eq!(parts("license-number", "서울 12-345678-90", &slots), expected);
    }

    #[test]
    fn a_card_expiry_in_two_boxes() {
        assert_eq!(
            parts("cc-exp", "03/27", &[text(2), text(2)]),
            Some(vec![t("03"), t("27")])
        );
        assert_eq!(
            parts("cc-exp", "2027-03", &[text(2), text(4)]),
            Some(vec![t("03"), t("2027")])
        );
    }
}
