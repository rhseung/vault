use std::sync::LazyLock;

use regex_lite::Regex;

use super::rules::{DIGIT, LOWER, Policy, SPECIAL, UPPER};

// 정책의 일부만 아는 출처(입력란 속성, 안내문, 제출 오류)에서 읽은 조건.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Constraints {
    pub min_length: Option<usize>,
    pub max_length: Option<usize>,
    pub required: Vec<Vec<char>>,
    // 안내문이 문자 종류를 하나라도 말하면 그 밖의 종류는 쓰지 않는다.
    pub allowed: Option<Vec<char>>,
    pub forbidden: Vec<char>,
    pub max_consecutive: Option<usize>,
    pub max_sequence: Option<usize>,
    pub avoid_username: bool,
    pub pattern: Option<String>,
}

impl Constraints {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    #[must_use]
    pub fn from_field(min_length: Option<usize>, max_length: Option<usize>, pattern: Option<&str>) -> Self {
        let pattern = pattern.map(str::trim).filter(|p| !p.is_empty());
        let mut out = Self {
            min_length: min_length.filter(|n| *n > 0),
            max_length: max_length.filter(|n| *n > 0),
            pattern: pattern.map(str::to_owned),
            ..Self::default()
        };
        if let Some((set, min, max)) = pattern.and_then(simple_pattern) {
            out.allowed = Some(set);
            out.min_length = out.min_length.max(min);
            out.max_length = match (out.max_length, max) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
        }
        out
    }

    pub fn merge(&mut self, other: Self) {
        self.min_length = self.min_length.max(other.min_length);
        self.max_length = match (self.max_length, other.max_length) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        for set in other.required {
            if !self.required.contains(&set) {
                self.required.push(set);
            }
        }
        self.allowed = match (self.allowed.take(), other.allowed) {
            (Some(a), Some(b)) => Some(a.into_iter().filter(|c| b.contains(c)).collect()),
            (a, b) => a.or(b),
        };
        self.forbidden.extend(other.forbidden);
        self.max_consecutive = min_some(self.max_consecutive, other.max_consecutive);
        self.max_sequence = min_some(self.max_sequence, other.max_sequence);
        self.avoid_username |= other.avoid_username;
        self.pattern = self.pattern.take().or(other.pattern);
    }

    // 정책을 이 조건에 맞게 좁힌다. 길이 범위가 겹치지 않으면 조건 쪽을 따른다.
    #[must_use]
    pub fn apply(&self, mut policy: Policy, username: Option<&str>) -> Policy {
        if let Some(min) = self.min_length {
            policy.min_length = policy.min_length.max(min);
        }
        if let Some(max) = self.max_length {
            policy.max_length = policy.max_length.min(max);
        }
        if policy.min_length > policy.max_length {
            policy.min_length = self.min_length.unwrap_or(0).min(policy.max_length);
        }
        let keep =
            |c: &char| !self.forbidden.contains(c) && self.allowed.as_ref().is_none_or(|set| set.contains(c));
        let narrowed: Vec<char> = policy.allowed.iter().copied().filter(keep).collect();
        if !narrowed.is_empty() {
            policy.allowed = narrowed;
        }
        policy.required = policy
            .required
            .into_iter()
            .map(|set| {
                let kept: Vec<char> = set
                    .iter()
                    .copied()
                    .filter(|c| policy.allowed.contains(c))
                    .collect();
                if kept.is_empty() { set } else { kept }
            })
            .filter(|set| set.iter().any(|c| policy.allowed.contains(c)))
            .collect();
        for set in &self.required {
            let kept: Vec<char> = set.iter().copied().filter(keep).collect();
            if !kept.is_empty() && !policy.required.contains(&kept) {
                policy.allowed.extend(&kept);
                policy.required.push(kept);
            }
        }
        policy.allowed.sort_unstable();
        policy.allowed.dedup();
        policy.min_length = policy
            .min_length
            .max(policy.required.len())
            .min(policy.max_length);
        policy.max_consecutive = min_some(policy.max_consecutive, self.max_consecutive);
        policy.max_sequence = min_some(policy.max_sequence, self.max_sequence);
        if self.avoid_username
            && let Some(name) = username.map(str::trim).filter(|n| !n.is_empty())
        {
            let local = name.split('@').next().unwrap_or(name);
            policy.avoid.push(local.to_owned());
        }
        if self.pattern.is_some() {
            policy.pattern.clone_from(&self.pattern);
        }
        policy.length = policy.length.clamp(policy.min_length, policy.max_length);
        policy
    }
}

fn min_some(a: Option<usize>, b: Option<usize>) -> Option<usize> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

// `[A-Za-z0-9!@#]{8,16}`처럼 문자 집합 하나에 횟수만 붙은 pattern에서 허용 문자와 길이를 읽는다.
fn simple_pattern(pattern: &str) -> Option<(Vec<char>, Option<usize>, Option<usize>)> {
    static SHAPE: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"^\^?\[([^\]]+)\]\{(\d+)(?:,(\d*))?\}\$?$").ok());
    let captures = SHAPE.as_ref()?.captures(pattern)?;
    let body: Vec<char> = captures.get(1)?.as_str().chars().collect();
    if body.first() == Some(&'^') {
        return None;
    }
    let mut set = Vec::new();
    let mut i = 0;
    while i < body.len() {
        let c = body[i];
        if c == '\\' {
            let next = *body.get(i + 1)?;
            match next {
                'd' => set.extend(DIGIT.chars()),
                'w' => set.extend(
                    UPPER
                        .chars()
                        .chain(LOWER.chars())
                        .chain(DIGIT.chars())
                        .chain(['_']),
                ),
                _ => set.push(next),
            }
            i += 2;
        } else if body.get(i + 1) == Some(&'-') && i + 2 < body.len() {
            let end = body[i + 2];
            set.extend((c..=end).filter(char::is_ascii_graphic));
            i += 3;
        } else {
            set.push(c);
            i += 1;
        }
    }
    set.sort_unstable();
    set.dedup();
    let min = captures.get(2)?.as_str().parse().ok();
    let max = match captures.get(3) {
        None => min,
        Some(m) if m.as_str().is_empty() => None,
        Some(m) => m.as_str().parse().ok(),
    };
    Some((set, min, max))
}

struct Patterns {
    range: Regex,
    at_least: Regex,
    at_most: Regex,
    repeat: Regex,
    sequence: Regex,
    username: Regex,
    negative: Regex,
}

static PATTERNS: LazyLock<Option<Patterns>> = LazyLock::new(|| {
    Some(Patterns {
        range: Regex::new(
            r"(?i)(\d{1,3})\s*(?:자|글자|characters?|chars?)?\s*(?:~|-|–|—|to|에서|and)\s*(\d{1,3})\s*(?:자|글자|자리|characters?|chars?)",
        )
        .ok()?,
        at_least: Regex::new(
            r"(?i)(?:(\d{1,3})\s*(?:자|글자|자리)\s*이상|(?:at least|minimum(?: of)?|min\.?)\s*(\d{1,3})|(\d{1,3})\s*(?:or more|\+)\s*(?:characters?|chars?)|(\d{1,3})\s*characters?\s*(?:minimum|or longer))",
        )
        .ok()?,
        at_most: Regex::new(
            r"(?i)(?:(\d{1,3})\s*(?:자|글자|자리)\s*(?:이하|이내|까지)|(?:at most|no more than|maximum(?: of)?|max\.?|up to)\s*(\d{1,3})|(\d{1,3})\s*(?:or fewer|characters?\s*maximum))",
        )
        .ok()?,
        repeat: Regex::new(
            r"(?i)(?:(?:동일|같은)\s*(?:한)?\s*(?:문자|숫자|글자)[^.。\n]{0,12}?(\d)\s*(?:번|회|자|개)|(\d)\s*(?:번|회|자|개)\s*이상\s*(?:반복|연속)|(?:repeat|identical|same)[^.\n]{0,24}?(\d)|(\d)\s*(?:or more\s*)?(?:repeated|identical|consecutive identical))",
        )
        .ok()?,
        sequence: Regex::new(
            r"(?i)(?:연속(?:된|적인|되는)?\s*(?:문자|숫자|글자|영문)|(?:sequential|consecutive)\s*(?:letters|numbers|characters|digits)|abc|123|qwerty)",
        )
        .ok()?,
        username: Regex::new(r"(?i)(?:아이디|ID|사용자\s*이름|user\s*name|username|이메일|email)").ok()?,
        negative: Regex::new(
            r"(?i)(?:불가|금지|제외|안\s*됩니다|안됩니다|않습니다|없습니다|할\s*수\s*없|사용하지|포함하지|not\s+(?:allowed|permitted|contain|include|use)|cannot|can't|must not|may not|avoid|no\s)",
        )
        .ok()?,
    })
});

fn number(captures: &regex_lite::Captures<'_>) -> Option<usize> {
    captures.iter().skip(1).flatten().next()?.as_str().parse().ok()
}

// "8~16자의 영문 대·소문자, 숫자, 특수문자를 사용하세요" 같은 안내문이나
// "비밀번호에 아이디를 포함할 수 없습니다" 같은 제출 오류를 문장 단위로 읽는다.
#[must_use]
pub fn read(text: &str) -> Constraints {
    let mut out = Constraints::default();
    let Some(p) = PATTERNS.as_ref() else {
        return out;
    };
    let mut mentioned: Vec<Vec<char>> = Vec::new();
    for sentence in text.split(['\n', '。', '•', '·']).flat_map(sentences) {
        let negative = p.negative.is_match(sentence);
        if let Some(c) = p.range.captures(sentence) {
            let a: Option<usize> = c.get(1).and_then(|m| m.as_str().parse().ok());
            let b: Option<usize> = c.get(2).and_then(|m| m.as_str().parse().ok());
            if let (Some(a), Some(b)) = (a, b) {
                out.min_length = out.min_length.max(Some(a.min(b)));
                out.max_length = min_some(out.max_length, Some(a.max(b)));
            }
        } else {
            if let Some(n) = p.at_least.captures(sentence).as_ref().and_then(number) {
                out.min_length = out.min_length.max(Some(n));
            }
            if let Some(n) = p.at_most.captures(sentence).as_ref().and_then(number) {
                out.max_length = min_some(out.max_length, Some(n));
            }
        }
        if let Some(n) = p.repeat.captures(sentence).as_ref().and_then(number) {
            // "3번 이상 반복 불가"는 두 번까지 된다는 뜻이다.
            out.max_consecutive = min_some(out.max_consecutive, Some(n.saturating_sub(1).max(1)));
        } else if negative && (sentence.contains("반복") || sentence.to_lowercase().contains("repeat")) {
            out.max_consecutive = min_some(out.max_consecutive, Some(2));
        }
        if negative && p.sequence.is_match(sentence) {
            out.max_sequence = min_some(out.max_sequence, Some(2));
        }
        if negative && p.username.is_match(sentence) && !p.range.is_match(sentence) {
            out.avoid_username = true;
        }
        let listed = specials(sentence);
        if negative && !listed.is_empty() && !mentions_required(sentence) {
            out.forbidden.extend(&listed);
            continue;
        }
        for set in classes(sentence, &listed) {
            if !mentioned.contains(&set) {
                mentioned.push(set);
            }
        }
    }
    if !mentioned.is_empty() {
        let mut allowed: Vec<char> = mentioned.iter().flatten().copied().collect();
        allowed.sort_unstable();
        allowed.dedup();
        out.allowed = Some(allowed);
        out.required = mentioned;
    }
    out.forbidden.sort_unstable();
    out.forbidden.dedup();
    out
}

// 마침표 뒤에 공백이 오는 곳에서 끊는다. "!@#." 같은 특수문자 목록 안의 마침표는 남긴다.
fn sentences(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.trim().is_empty() {
            return None;
        }
        let cut = rest
            .char_indices()
            .find(|(i, c)| {
                matches!(c, '.' | '?' | '!')
                    && rest[i + 1..].starts_with(' ')
                    && !rest[..*i].ends_with(|p: char| p.is_ascii_punctuation())
            })
            .map_or(rest.len(), |(i, _)| i + 1);
        let (head, tail) = rest.split_at(cut);
        rest = tail;
        Some(head)
    })
}

fn mentions_required(sentence: &str) -> bool {
    let lower = sentence.to_lowercase();
    [
        "포함",
        "조합",
        "사용하세요",
        "사용해",
        "필수",
        "must include",
        "must contain",
        "include",
        "at least one",
    ]
    .iter()
    .any(|w| lower.contains(w))
        && !["포함할 수 없", "포함하지", "포함 불가"]
            .iter()
            .any(|w| lower.contains(w))
}

// 특수문자 낱말 바로 뒤 괄호나 쌍점 다음에 나오는 기호 목록.
fn specials(sentence: &str) -> Vec<char> {
    let lower = sentence.to_lowercase();
    let Some(start) = [
        "특수문자",
        "특수 문자",
        "기호",
        "special characters",
        "special character",
        "symbols",
        "symbol",
    ]
    .iter()
    .filter_map(|w| lower.find(w).map(|i| i + w.len()))
    .min() else {
        return Vec::new();
    };
    let tail =
        lower[start..].trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '는' | '은' | '중'));
    let body = if let Some(body) = tail.strip_prefix(['(', ':', '：']) {
        &body[..body.find([')', '\n']).unwrap_or(body.len())]
    } else {
        // "특수문자 중 <, >는"처럼 괄호 없이 바로 나열한 경우.
        let end = tail
            .find(|c: char| !(c.is_ascii_punctuation() || c.is_whitespace()))
            .unwrap_or(tail.len());
        &tail[..end]
    };
    let mut out: Vec<char> = body
        .chars()
        .filter(|c| c.is_ascii_punctuation() && *c != ',' && SPECIAL.contains(*c))
        .collect();
    // "(!, @, #)"처럼 쉼표로 나열하면 쉼표는 구분자다. 쉼표만 따로 적힌 경우는 문자로 본다.
    if body.contains(",,") {
        out.push(',');
    }
    if body.trim_end().ends_with('.')
        && !body.trim_end().ends_with("..")
        && let Some(i) = out.iter().rposition(|c| *c == '.')
    {
        out.remove(i);
    }
    out.sort_unstable();
    out.dedup();
    if out.len() < 2 { Vec::new() } else { out }
}

fn classes(sentence: &str, listed: &[char]) -> Vec<Vec<char>> {
    let lower = sentence.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    let mut out = Vec::new();
    let both = has(&[
        "대·소문자",
        "대소문자",
        "대/소문자",
        "대, 소문자",
        "대문자와 소문자",
        "upper and lower",
        "upper- and lower",
        "mixed case",
    ]);
    let upper = both || has(&["대문자", "uppercase", "upper case", "capital"]);
    let lower_case = both || has(&["소문자", "lowercase", "lower case"]);
    if upper {
        out.push(UPPER.chars().collect());
    }
    if lower_case {
        out.push(LOWER.chars().collect());
    }
    if !upper && !lower_case && has(&["영문", "영어", "알파벳", "letter", "alphabet"]) {
        out.push(UPPER.chars().chain(LOWER.chars()).collect());
    }
    if has(&["숫자", "number", "digit", "numeral"])
        && !has(&["숫자만", "only number", "numbers only", "digits only"])
    {
        out.push(DIGIT.chars().collect());
    }
    if has(&["특수문자", "특수 문자", "기호", "special", "symbol"]) {
        out.push(if listed.is_empty() {
            SPECIAL.chars().collect()
        } else {
            listed.to_vec()
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Constraints, read};
    use crate::password::rules::{DIGIT, LOWER, Policy, UPPER};

    #[test]
    fn reads_korean_instructions() {
        let c = read("8~16자의 영문 대·소문자, 숫자, 특수문자(!@#$%^&*)를 사용하세요.");
        assert_eq!((c.min_length, c.max_length), (Some(8), Some(16)));
        assert_eq!(c.required.len(), 4);
        assert_eq!(c.required[3], "!#$%&*@^".chars().collect::<Vec<_>>());
        let allowed = c.allowed.unwrap_or_default();
        assert!(allowed.contains(&'a') && allowed.contains(&'Z') && !allowed.contains(&'~'));
    }

    #[test]
    fn letters_and_digits_only_rule_out_specials() {
        let c = read("비밀번호는 영문, 숫자 조합 10자 이상");
        assert_eq!(c.min_length, Some(10));
        let allowed = c.allowed.unwrap_or_default();
        assert!(allowed.iter().all(char::is_ascii_alphanumeric));
        assert_eq!(c.required.len(), 2);
    }

    #[test]
    fn reads_bans() {
        let c = read(
            "연속된 문자나 숫자는 사용할 수 없습니다. 동일한 문자를 3번 이상 반복할 수 없습니다. 아이디를 포함할 수 없습니다. 특수문자 중 <, >는 사용할 수 없습니다.",
        );
        assert_eq!(c.max_sequence, Some(2));
        assert_eq!(c.max_consecutive, Some(2));
        assert!(c.avoid_username);
        assert_eq!(c.forbidden, vec!['<', '>']);
    }

    #[test]
    fn reads_english() {
        let c = read(
            "Password must be at least 12 characters and include an uppercase letter, a number and a symbol. No more than 64 characters.",
        );
        assert_eq!((c.min_length, c.max_length), (Some(12), Some(64)));
        assert_eq!(c.required.len(), 3);
        let c = read("Use 8 to 20 characters. Must not contain your username.");
        assert_eq!((c.min_length, c.max_length), (Some(8), Some(20)));
        assert!(c.avoid_username);
    }

    #[test]
    fn field_attributes_and_pattern() {
        let c = Constraints::from_field(Some(6), Some(30), Some("[A-Za-z0-9]{8,12}"));
        assert_eq!((c.min_length, c.max_length), (Some(8), Some(12)));
        assert_eq!(c.allowed.as_ref().map(Vec::len), Some(62));
        let policy = c.apply(Policy::default(), None);
        assert_eq!((policy.min_length, policy.max_length, policy.length), (8, 12, 12));
        assert!(policy.allowed.iter().all(char::is_ascii_alphanumeric));
        assert_eq!(policy.required.len(), 3);
    }

    #[test]
    fn apply_adds_requirements_and_username() {
        let c = read("특수문자(!@)를 포함해야 합니다. 아이디는 사용할 수 없습니다.");
        let policy = c.apply(Policy::default(), Some("ryu@example.com"));
        assert!(policy.required.contains(&vec!['!', '@']));
        assert_eq!(policy.avoid, vec!["ryu".to_owned()]);
        let plain = read("hello");
        assert!(plain.is_empty());
        let _ = (UPPER, LOWER, DIGIT);
    }
}
