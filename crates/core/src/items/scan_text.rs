use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use crate::model::{Secret, State};
use crate::registry::{Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    /// `card`, `drivers-license` or `resident-card`.
    #[serde(rename = "type")]
    pub item_type: String,
    /// Lines of text recognized in the photo, top to bottom.
    pub lines: Vec<Secret>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    #[serde(rename = "type")]
    pub item_type: String,
    pub fields: BTreeMap<String, Secret>,
}

// 사진에서 읽은 글자 줄을 항목 칸으로 나눈다. 찾지 못한 칸은 비워 두고 사용자가 확인 화면에서 채운다.
#[query(
    id = "item.scan-text",
    summary = "Split text recognized in a card or ID photo into item fields",
    access = "read"
)]
pub fn run(_state: &State, input: Input, _env: &Env) -> Result<Output, OpError> {
    let lines: Vec<&str> = input
        .lines
        .iter()
        .map(|l| l.expose().trim())
        .filter(|l| !l.is_empty())
        .collect();
    let mut fields = BTreeMap::new();
    let mut put = |id: &str, value: Option<String>| {
        if let Some(value) = value.filter(|v| !v.is_empty()) {
            fields.insert(id.to_owned(), Secret::new(value));
        }
    };
    match input.item_type.as_str() {
        "card" => {
            put("number", lines.iter().find_map(|l| card_number(l)));
            put("expiry", lines.iter().find_map(|l| expiry(l)));
            put(
                "holder",
                lines.iter().find(|l| holder(l)).map(|l| (*l).to_owned()),
            );
        }
        "drivers-license" => {
            put("number", lines.iter().find_map(|l| license_number(l)));
            put("class", lines.iter().find_map(|l| license_class(l)));
            put("name", korean_name(&lines));
            let dates: Vec<String> = lines.iter().flat_map(|l| dates(l)).collect();
            put(
                "birthday",
                lines
                    .iter()
                    .find_map(|l| rrn(l))
                    .and_then(|(front, back)| birthday(&front, &back)),
            );
            // 면허증 앞면의 마지막 날짜가 발급일이다. 그 앞은 적성검사 기간.
            put("issue-date", dates.last().cloned());
        }
        "resident-card" => {
            let number = lines.iter().find_map(|l| rrn(l));
            put("rrn-front", number.as_ref().map(|(front, _)| front.clone()));
            put("rrn-back", number.map(|(_, back)| back));
            put("name", korean_name(&lines));
            put("issue-date", lines.iter().flat_map(|l| dates(l)).last());
            put(
                "issuer",
                lines.iter().find(|l| resident_issuer(l)).map(|l| (*l).to_owned()),
            );
        }
        other => return Err(OpError::UnknownItemType(other.to_owned())),
    }
    Ok(Output {
        item_type: input.item_type,
        fields,
    })
}

fn card_number(line: &str) -> Option<String> {
    if line
        .chars()
        .any(|c| !(c.is_ascii_digit() || c == ' ' || c == '-'))
    {
        return None;
    }
    let digits: String = line.chars().filter(char::is_ascii_digit).collect();
    ((13..=19).contains(&digits.len()) && luhn(&digits)).then_some(digits)
}

fn luhn(digits: &str) -> bool {
    let sum: u32 = digits
        .chars()
        .rev()
        .filter_map(|c| c.to_digit(10))
        .enumerate()
        .map(|(i, d)| {
            if i.is_multiple_of(2) {
                d
            } else {
                let doubled = d * 2;
                if doubled > 9 { doubled - 9 } else { doubled }
            }
        })
        .sum();
    sum.is_multiple_of(10)
}

// "VALID THRU 04/28", "04/2028" → 2028-04. 날짜(04/28/2028)의 일부는 받지 않는다.
fn expiry(line: &str) -> Option<String> {
    let chars: Vec<char> = line.chars().collect();
    (0..chars.len()).find_map(|i| {
        let month = number_at(&chars, i, 2)?;
        if chars.get(i + 2) != Some(&'/')
            || i.checked_sub(1)
                .and_then(|p| chars.get(p))
                .is_some_and(char::is_ascii_digit)
        {
            return None;
        }
        let year_digits = chars[i + 3..].iter().take_while(|c| c.is_ascii_digit()).count();
        if !(1..=12).contains(&month) || chars.get(i + 3 + year_digits) == Some(&'/') {
            return None;
        }
        let year = match year_digits {
            2 => 2000 + number_at(&chars, i + 3, 2)?,
            4 => number_at(&chars, i + 3, 4)?,
            _ => return None,
        };
        Some(format!("{year:04}-{month:02}"))
    })
}

fn number_at(chars: &[char], start: usize, len: usize) -> Option<u32> {
    let slice = chars.get(start..start + len)?;
    if !slice.iter().all(char::is_ascii_digit) {
        return None;
    }
    slice.iter().collect::<String>().parse().ok()
}

const NOT_NAMES: &[&str] = &[
    "VALID",
    "THRU",
    "CARD",
    "BANK",
    "DEBIT",
    "CREDIT",
    "MONTH",
    "YEAR",
    "GOOD",
    "MEMBER",
    "SINCE",
    "VISA",
    "MASTERCARD",
];

fn holder(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    words.len() >= 2
        && line
            .chars()
            .all(|c| c.is_ascii_uppercase() || c == ' ' || c == '.' || c == '-')
        && !words.iter().any(|w| NOT_NAMES.contains(w))
}

// 문자 모양: d는 숫자, 나머지는 그 글자. 앞뒤가 숫자면 더 긴 번호의 일부라 받지 않는다.
fn find_shape(text: &str, shape: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().filter(|c| *c != ' ').collect();
    let pattern: Vec<char> = shape.chars().collect();
    (0..chars.len()).find_map(|i| {
        let window = chars.get(i..i + pattern.len())?;
        let fits = window
            .iter()
            .zip(&pattern)
            .all(|(c, p)| if *p == 'd' { c.is_ascii_digit() } else { c == p });
        let bounded = !i
            .checked_sub(1)
            .and_then(|p| chars.get(p))
            .is_some_and(char::is_ascii_digit)
            && !chars.get(i + pattern.len()).is_some_and(char::is_ascii_digit);
        (fits && bounded).then(|| window.iter().collect())
    })
}

fn rrn(line: &str) -> Option<(String, String)> {
    let found = find_shape(line, "dddddd-ddddddd")?;
    let (front, back) = found.split_once('-')?;
    Some((front.to_owned(), back.to_owned()))
}

// 뒷자리 첫 숫자가 태어난 세기를 알려 준다(1·2·5·6은 1900년대, 3·4·7·8은 2000년대).
fn birthday(front: &str, back: &str) -> Option<String> {
    let century = match back.chars().next()? {
        '1' | '2' | '5' | '6' => 1900,
        '3' | '4' | '7' | '8' => 2000,
        '9' | '0' => 1800,
        _ => return None,
    };
    let year: u32 = front.get(0..2)?.parse().ok()?;
    let month: u32 = front.get(2..4)?.parse().ok()?;
    let day: u32 = front.get(4..6)?.parse().ok()?;
    ((1..=12).contains(&month) && (1..=31).contains(&day))
        .then(|| format!("{:04}-{month:02}-{day:02}", century + year))
}

// 새 형식 11-23-456789-01, 옛 형식은 지역 이름 뒤에 23-456789-01.
fn license_number(line: &str) -> Option<String> {
    if let Some(number) = find_shape(line, "dd-dd-dddddd-dd") {
        return Some(number);
    }
    let old = find_shape(line, "dd-dddddd-dd")?;
    let region: String = line
        .chars()
        .take_while(|c| !c.is_ascii_digit())
        .filter(|c| !c.is_whitespace())
        .collect();
    Some(if region.is_empty() {
        old
    } else {
        format!("{region} {old}")
    })
}

fn license_class(line: &str) -> Option<String> {
    const KINDS: &[&str] = &["대형", "보통", "소형", "특수", "원동기"];
    let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    ["1종", "2종"].iter().find_map(|grade| {
        let rest = compact.split_once(grade)?.1;
        KINDS
            .iter()
            .find(|kind| rest.starts_with(**kind))
            .map(|kind| format!("{grade} {kind}"))
    })
}

const NOT_KOREAN_NAMES: &[&str] = &[
    "주민등록증",
    "운전면허증",
    "자동차운전면허증",
    "대한민국",
    "적성검사",
    "갱신기간",
    "조건",
    "발급일",
];

// 이름은 한글 두세 글자(드물게 네 글자) 한 줄이다. 한자 병기 "(洪吉童)"는 떼고 본다.
fn korean_name(lines: &[&str]) -> Option<String> {
    lines.iter().find_map(|line| {
        let name = line.split('(').next()?.trim();
        let count = name.chars().count();
        ((2..=4).contains(&count)
            && name.chars().all(|c| ('가'..='힣').contains(&c))
            && !NOT_KOREAN_NAMES.contains(&name)
            && !resident_issuer(name))
        .then(|| name.to_owned())
    })
}

fn resident_issuer(line: &str) -> bool {
    ["구청장", "시장", "군수", "동장", "읍장", "면장"]
        .iter()
        .any(|title| line.trim_end().ends_with(title))
}

// "2021.03.04.", "2021. 3. 4", "2021년 3월 4일" → 2021-03-04.
fn dates(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().filter(|c| !c.is_whitespace()).collect();
    let mut found = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if let Some((date, end)) = date_at(&chars, i) {
            found.push(date);
            i = end;
        } else {
            i += 1;
        }
    }
    found
}

fn date_at(chars: &[char], start: usize) -> Option<(String, usize)> {
    if start
        .checked_sub(1)
        .and_then(|p| chars.get(p))
        .is_some_and(char::is_ascii_digit)
    {
        return None;
    }
    let year = number_at(chars, start, 4)?;
    let mut at = start + 4;
    let mut parts = [0; 2];
    for part in &mut parts {
        if !matches!(chars.get(at), Some('.' | '-' | '/' | '년' | '월')) {
            return None;
        }
        at += 1;
        let len = chars[at..].iter().take_while(|c| c.is_ascii_digit()).count();
        if !(1..=2).contains(&len) {
            return None;
        }
        *part = number_at(chars, at, len)?;
        at += len;
    }
    let [month, day] = parts;
    ((1900..=2100).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day))
        .then(|| (format!("{year:04}-{month:02}-{day:02}"), at))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::model::State;
    use crate::registry::{Caller, Env};

    fn scan(item_type: &str, lines: &[&str]) -> Value {
        super::SPEC
            .run(
                &State::default(),
                json!({ "type": item_type, "lines": lines }),
                &Env::fixed(Caller::Human),
            )
            .map_or(Value::Null, |o| o.output["fields"].clone())
    }

    #[test]
    fn reads_a_payment_card() {
        let fields = scan(
            "card",
            &[
                "SAMPLE BANK",
                "4242 4242 4242 4242",
                "VALID THRU 04/28",
                "MEMBER SINCE 2019",
                "HONG GILDONG",
            ],
        );
        assert_eq!(fields["number"], "4242424242424242");
        assert_eq!(fields["expiry"], "2028-04");
        assert_eq!(fields["holder"], "HONG GILDONG");
    }

    #[test]
    fn skips_numbers_that_fail_the_check_digit() {
        let fields = scan("card", &["4242 4242 4242 4241", "12/31/2027"]);
        assert!(fields.get("number").is_none());
        assert!(fields.get("expiry").is_none());
    }

    #[test]
    fn reads_a_korean_drivers_license() {
        let fields = scan(
            "drivers-license",
            &[
                "자동차운전면허증",
                "1종 보통",
                "11-23-456789-01",
                "홍길동",
                "900101-1234567",
                "2030.01.01 ~ 2030.12.31",
                "2020. 3. 4.",
                "서울특별시경찰청장",
            ],
        );
        assert_eq!(fields["number"], "11-23-456789-01");
        assert_eq!(fields["class"], "1종 보통");
        assert_eq!(fields["name"], "홍길동");
        assert_eq!(fields["birthday"], "1990-01-01");
        assert_eq!(fields["issue-date"], "2020-03-04");
    }

    #[test]
    fn reads_the_old_license_format_with_its_region() {
        let fields = scan("drivers-license", &["서울 23-456789-01"]);
        assert_eq!(fields["number"], "서울 23-456789-01");
    }

    #[test]
    fn reads_a_resident_card() {
        let fields = scan(
            "resident-card",
            &[
                "주민등록증",
                "홍길동(洪吉童)",
                "010203-3456789",
                "서울특별시 종로구 세종대로 1",
                "2021.5.6.",
                "서울특별시 종로구청장",
            ],
        );
        assert_eq!(fields["name"], "홍길동");
        assert_eq!(fields["rrn-front"], "010203");
        assert_eq!(fields["rrn-back"], "3456789");
        assert_eq!(fields["issue-date"], "2021-05-06");
        assert_eq!(fields["issuer"], "서울특별시 종로구청장");
    }
}
