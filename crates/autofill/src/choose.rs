use std::sync::LazyLock;

use serde::Deserialize;

#[derive(Debug, Clone, Copy)]
pub struct Choice<'a> {
    pub value: &'a str,
    pub text: &'a str,
}

#[derive(Deserialize)]
struct Named {
    code: String,
    names: Vec<String>,
}

#[derive(Deserialize)]
struct Banks {
    banks: Vec<Named>,
}

#[derive(Deserialize)]
struct Regions {
    regions: Vec<Named>,
}

static BANKS: LazyLock<Vec<Named>> = LazyLock::new(|| {
    toml::from_str::<Banks>(include_str!("../../../catalog/korea/banks.toml")).map_or_default(|b| b.banks)
});

static REGIONS: LazyLock<Vec<Named>> = LazyLock::new(|| {
    toml::from_str::<Regions>(include_str!("../../../catalog/korea/license-regions.toml"))
        .map_or_default(|r| r.regions)
});

// 드롭다운 글자는 "국민(KB)", "KB 국민은행", "(주)카카오뱅크"처럼 제각각이다. 괄호 안, 공백, 회사 표기, 끝의 "은행"을 걷어 내고 비교한다.
fn key(raw: &str) -> String {
    let mut out = String::new();
    let mut depth = 0u32;
    for c in raw.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth > 0 || c.is_whitespace() => {}
            _ => out.extend(c.to_lowercase()),
        }
    }
    let out = out.replace("주식회사", "");
    if let Some(stem) = out.strip_suffix("은행") {
        return stem.to_owned();
    }
    out
}

fn find<'n>(table: &'n [Named], value: &str) -> Option<&'n Named> {
    let wanted = key(value);
    let digits: String = value.chars().filter(char::is_ascii_digit).collect();
    table
        .iter()
        .find(|n| n.names.iter().any(|name| key(name) == wanted))
        .or_else(|| table.iter().find(|n| !digits.is_empty() && n.code == digits))
}

fn pick_named(named: &Named, options: &[Choice<'_>]) -> Option<usize> {
    let keys: Vec<String> = named.names.iter().map(|n| key(n)).collect();
    options
        .iter()
        .position(|o| keys.contains(&key(o.text)) || keys.contains(&key(o.value)))
        // 글자로 못 찾을 때만 값을 코드로 본다. 값이 1, 2, 3 같은 순번인 사이트가 있어서 세 자리가 정확히 같을 때만 쓴다.
        .or_else(|| options.iter().position(|o| o.value.trim() == named.code))
}

pub fn bank(value: &str, options: &[Choice<'_>]) -> Option<usize> {
    pick_named(find(&BANKS, value)?, options)
}

pub fn license_region(value: &str, options: &[Choice<'_>]) -> Option<usize> {
    let named = find(&REGIONS, value)?;
    let code_text = options
        .iter()
        .position(|o| o.text.chars().filter(char::is_ascii_digit).collect::<String>() == named.code);
    pick_named(named, options).or(code_text)
}

pub fn region_code(value: &str) -> Option<&'static str> {
    REGIONS
        .iter()
        .find(|n| n.names.iter().any(|name| key(name) == key(value)))
        .map(|n| n.code.as_str())
}

fn number(raw: &str) -> Option<u32> {
    let digits: String = raw.chars().filter(char::is_ascii_digit).collect();
    if digits.is_empty() || digits.len() > 9 {
        return None;
    }
    digits.parse().ok()
}

// 연·월·일 드롭다운은 "03", "3", "3월"처럼 앞자리 0과 단위가 사이트마다 달라 숫자로 바꿔 비교한다.
pub fn number_option(value: u32, options: &[Choice<'_>]) -> Option<usize> {
    options
        .iter()
        .position(|o| number(o.value) == Some(value))
        .or_else(|| options.iter().position(|o| number(o.text) == Some(value)))
}

// 휴대폰 앞자리는 010과 10이 다른 값이라 숫자가 아니라 글자 그대로 비교한다.
pub fn digits_option(digits: &str, options: &[Choice<'_>]) -> Option<usize> {
    let same = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>() == digits;
    options
        .iter()
        .position(|o| same(o.value))
        .or_else(|| options.iter().position(|o| same(o.text)))
}

pub fn text_option(value: &str, options: &[Choice<'_>]) -> Option<usize> {
    let wanted = key(value);
    if wanted.is_empty() {
        return None;
    }
    options
        .iter()
        .position(|o| key(o.value) == wanted)
        .or_else(|| options.iter().position(|o| key(o.text) == wanted))
}

pub fn direct_entry(options: &[Choice<'_>]) -> Option<usize> {
    options.iter().position(|o| {
        let text = key(o.text);
        text.contains("직접") || text == "self" || text == "other" || key(o.value) == "direct"
    })
}

const MALE: [&str; 5] = ["남", "남자", "남성", "m", "male"];
const FEMALE: [&str; 5] = ["여", "여자", "여성", "f", "female"];

pub fn sex(value: &str, options: &[Choice<'_>]) -> Option<usize> {
    let wanted = key(value);
    let group = if MALE.contains(&wanted.as_str()) {
        &MALE
    } else if FEMALE.contains(&wanted.as_str()) {
        &FEMALE
    } else {
        return text_option(value, options);
    };
    options
        .iter()
        .position(|o| group.contains(&key(o.text).as_str()) || group.contains(&key(o.value).as_str()))
}

pub fn choose(kind: &str, value: &str, options: &[Choice<'_>]) -> Option<usize> {
    match kind {
        "bank" => bank(value, options),
        "sex" => sex(value, options),
        _ => text_option(value, options),
    }
}

#[cfg(test)]
mod tests {
    use super::{Choice, bank, choose, direct_entry, license_region, number_option, sex};

    fn options<'a>(pairs: &'a [(&'a str, &'a str)]) -> Vec<Choice<'a>> {
        pairs
            .iter()
            .map(|&(value, text)| Choice { value, text })
            .collect()
    }

    #[test]
    fn every_bundled_table_loads() {
        assert!(super::BANKS.len() > 20);
        assert!(super::REGIONS.len() > 15);
    }

    #[test]
    fn picks_a_bank_whatever_the_site_calls_it() {
        let list = options(&[
            ("", "은행 선택"),
            ("1", "KB국민은행"),
            ("2", "신한"),
            ("3", "카카오뱅크(주)"),
            ("4", "KEB하나"),
        ]);
        assert_eq!(bank("국민은행", &list), Some(1));
        assert_eq!(bank("신한은행", &list), Some(2));
        assert_eq!(bank("카카오뱅크", &list), Some(3));
        assert_eq!(bank("하나은행", &list), Some(4));
        assert_eq!(bank("토스뱅크", &list), None);
    }

    #[test]
    fn falls_back_to_the_bank_code() {
        let list = options(&[("004", "국민 (KB)"), ("090", "카뱅"), ("088", "SH")]);
        assert_eq!(bank("카카오뱅크", &list), Some(1));
        assert_eq!(bank("KB국민은행", &list), Some(0));
    }

    #[test]
    fn does_not_mistake_a_card_company_for_a_bank() {
        let list = options(&[("a", "KB국민카드"), ("b", "KB증권")]);
        assert_eq!(bank("KB국민은행", &list), None);
    }

    #[test]
    fn license_region_by_name_or_number() {
        let names = options(&[("seoul", "서울"), ("busan", "부산")]);
        assert_eq!(license_region("12", &names), Some(1));
        let numbers = options(&[("", "선택"), ("11", "11"), ("12", "12")]);
        assert_eq!(license_region("서울", &numbers), Some(1));
    }

    #[test]
    fn numbers_ignore_zero_padding_and_units() {
        let months = options(&[("", "월"), ("01", "1월"), ("03", "3월")]);
        assert_eq!(number_option(3, &months), Some(2));
        let days = options(&[("1", "1일"), ("7", "7일")]);
        assert_eq!(number_option(7, &days), Some(1));
    }

    #[test]
    fn finds_the_direct_entry_option() {
        let domains = options(&[("naver.com", "naver.com"), ("", "직접 입력")]);
        assert_eq!(direct_entry(&domains), Some(1));
        assert_eq!(choose("email-domain", "naver.com", &domains), Some(0));
    }

    #[test]
    fn sex_accepts_any_spelling() {
        let list = options(&[("M", "남자"), ("F", "여자")]);
        assert_eq!(sex("여", &list), Some(1));
        assert_eq!(sex("male", &list), Some(0));
    }
}
