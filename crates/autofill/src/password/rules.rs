// Apple password-manager-resources의 passwordrules 문법:
// `minlength: 8; maxlength: 16; required: lower; required: upper, digit; allowed: [!@#]; max-consecutive: 2;`
// required 한 줄은 그 안의 종류 중 하나 이상을 뜻한다. max-sequence(abc, 321 같은 연속 문자 길이 상한)는 Vault가 더한 키다.

pub const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
pub const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";
pub const DIGIT: &str = "0123456789";
pub const SPECIAL: &str = "-~!@#$%^&*_+=`|(){}[:;\"'<>,.?]";
// 아무 정책이 없을 때 쓰는 특수문자. 셸·URL·따옴표에서 말썽이 적은 것만 고른다.
pub const SAFE_SPECIAL: &str = "-_!@#%*+=?";
const AMBIGUOUS: &str = "0O1lI|`'\"";
pub const DEFAULT_LENGTH: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    // 사이트가 받아 주는 길이 범위와, 그 안에서 만들 길이.
    pub min_length: usize,
    pub max_length: usize,
    pub length: usize,
    pub required: Vec<Vec<char>>,
    pub allowed: Vec<char>,
    pub max_consecutive: Option<usize>,
    pub max_sequence: Option<usize>,
    // 페이지에서만 아는 조건이라 저장하는 규칙 문자열에는 넣지 않는다.
    pub avoid: Vec<String>,
    pub pattern: Option<String>,
}

impl Default for Policy {
    fn default() -> Self {
        let required: Vec<Vec<char>> = [LOWER, UPPER, DIGIT, SAFE_SPECIAL]
            .iter()
            .map(|set| {
                let mut chars: Vec<char> = set.chars().collect();
                chars.sort_unstable();
                chars
            })
            .collect();
        Self {
            min_length: required.len(),
            max_length: usize::MAX,
            length: DEFAULT_LENGTH,
            allowed: union(&required),
            required,
            max_consecutive: None,
            max_sequence: None,
            avoid: Vec::new(),
            pattern: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleError {
    Unknown(String),
    Number(String),
    Empty,
    Length,
}

impl std::fmt::Display for RuleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unknown(name) => write!(f, "unknown rule `{name}`"),
            Self::Number(name) => write!(f, "`{name}` takes a number"),
            Self::Empty => write!(f, "the rules allow no characters"),
            Self::Length => write!(f, "minlength is larger than maxlength"),
        }
    }
}

impl std::error::Error for RuleError {}

fn union(sets: &[Vec<char>]) -> Vec<char> {
    let mut out: Vec<char> = sets.iter().flatten().copied().collect();
    out.sort_unstable();
    out.dedup();
    out
}

fn class(token: &str) -> Option<Vec<char>> {
    let token = token.trim();
    if let Some(custom) = token.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
        // 공백도 문자로 쓸 수 있지만, 만든 비밀번호를 옮겨 적다 잃기 쉬워 넣지 않는다.
        return Some(custom.chars().filter(|c| !c.is_whitespace()).collect());
    }
    Some(match token {
        "upper" => UPPER.chars().collect(),
        "lower" => LOWER.chars().collect(),
        "digit" => DIGIT.chars().collect(),
        "special" => SPECIAL.chars().collect(),
        // unicode 전체에서 뽑지는 않는다. 입력과 기억에 문제가 없는 ASCII로 좁힌다.
        "ascii-printable" | "unicode" => (0x21u8..0x7f).map(char::from).collect(),
        _ => return None,
    })
}

// sep으로 나눈다. [ ] 안의 sep은 문자다. Apple 목록에는 `[-[]]`처럼 대괄호를 문자로 담은 집합이 있어서,
// `]`는 뒤에 공백을 건너 sep이나 끝이 올 때만 닫는 괄호로 본다.
fn split_outside(value: &str, sep: char) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut in_brackets = false;
    for (i, c) in value.char_indices() {
        if c == '[' && !in_brackets {
            in_brackets = true;
        } else if c == ']' && in_brackets {
            let next = value[i + 1..].trim_start().chars().next();
            if next.is_none() || next == Some(sep) || (sep == ',' && next == Some(';')) {
                in_brackets = false;
            }
        } else if c == sep && !in_brackets {
            out.push(&value[start..i]);
            start = i + 1;
        }
    }
    out.push(&value[start..]);
    out
}

fn classes(value: &str) -> Result<Vec<char>, RuleError> {
    let mut out = Vec::new();
    for token in split_outside(value, ',')
        .into_iter()
        .filter(|t| !t.trim().is_empty())
    {
        out.extend(class(token).ok_or_else(|| RuleError::Unknown(token.trim().to_owned()))?);
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

pub fn parse(rules: &str, default_length: usize) -> Result<Policy, RuleError> {
    let mut min = None;
    let mut max = None;
    let mut required = Vec::new();
    let mut allowed = Vec::new();
    let mut max_consecutive = None;
    let mut max_sequence = None;
    for rule in split_outside(rules, ';')
        .into_iter()
        .map(str::trim)
        .filter(|r| !r.is_empty())
    {
        let (name, value) = rule.split_once(':').unwrap_or((rule, ""));
        let (name, value) = (name.trim().to_lowercase(), value.trim());
        let number = || {
            value
                .parse::<usize>()
                .map_err(|_| RuleError::Number(name.clone()))
        };
        match name.as_str() {
            "minlength" => min = Some(number()?),
            "maxlength" => max = Some(number()?),
            "max-consecutive" => max_consecutive = Some(number()?),
            "max-sequence" => max_sequence = Some(number()?),
            "required" => required.push(classes(value)?),
            "allowed" => allowed.extend(classes(value)?),
            _ => return Err(RuleError::Unknown(name)),
        }
    }
    required.retain(|set: &Vec<char>| !set.is_empty());
    if required.is_empty() && allowed.is_empty() {
        let defaults = Policy::default();
        required = defaults.required;
    }
    allowed.extend(required.iter().flatten());
    allowed.sort_unstable();
    allowed.dedup();
    if allowed.is_empty() {
        return Err(RuleError::Empty);
    }
    let min_length = min.unwrap_or(0).max(required.len());
    let max_length = max.unwrap_or(usize::MAX);
    if min_length > max_length {
        return Err(RuleError::Length);
    }
    Ok(Policy {
        min_length,
        max_length,
        length: default_length.clamp(min_length, max_length),
        required,
        allowed,
        max_consecutive,
        max_sequence,
        avoid: Vec::new(),
        pattern: None,
    })
}

fn describe(set: &[char]) -> String {
    let has = |chars: &str| chars.chars().all(|c| set.contains(&c));
    let mut names = Vec::new();
    let mut rest: Vec<char> = set.to_vec();
    for (name, chars) in [
        ("upper", UPPER),
        ("lower", LOWER),
        ("digit", DIGIT),
        ("special", SPECIAL),
    ] {
        if has(chars) {
            names.push(name.to_owned());
            rest.retain(|c| !chars.contains(*c));
        }
    }
    if !rest.is_empty() {
        // `]`는 대괄호 안 맨 앞에, `-`는 맨 뒤에 두어야 Apple 파서가 문자로 읽는다.
        rest.sort_by_key(|c| match c {
            ']' => 0,
            '-' => 2,
            _ => 1,
        });
        names.push(format!("[{}]", rest.into_iter().collect::<String>()));
    }
    names.join(", ")
}

impl Policy {
    // 사이트별로 저장하는 규칙 문자열. parse로 다시 읽으면 같은 정책이 된다.
    #[must_use]
    pub fn to_rules(&self) -> String {
        let mut out = vec![format!("minlength: {}", self.min_length)];
        if self.max_length != usize::MAX {
            out.push(format!("maxlength: {}", self.max_length));
        }
        out.extend(
            self.required
                .iter()
                .map(|set| format!("required: {}", describe(set))),
        );
        out.push(format!("allowed: {}", describe(&self.allowed)));
        if let Some(n) = self.max_consecutive {
            out.push(format!("max-consecutive: {n}"));
        }
        if let Some(n) = self.max_sequence {
            out.push(format!("max-sequence: {n}"));
        }
        out.join("; ") + ";"
    }

    #[must_use]
    pub fn with_length(mut self, length: usize) -> Self {
        self.length = length.clamp(self.min_length, self.max_length);
        self
    }

    // 헷갈리는 문자를 뺀다. 빼서 비는 집합은 그대로 둔다.
    #[must_use]
    pub fn without_ambiguous(mut self) -> Self {
        let strip = |set: &[char]| -> Vec<char> {
            let kept: Vec<char> = set.iter().copied().filter(|c| !AMBIGUOUS.contains(*c)).collect();
            if kept.is_empty() { set.to_vec() } else { kept }
        };
        self.required = self.required.iter().map(|s| strip(s)).collect();
        self.allowed = strip(&self.allowed);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::{Policy, RuleError, parse};

    #[test]
    fn reads_apple_rules() {
        let policy = parse(
            "minlength: 8; maxlength: 16; required: lower; required: upper; required: digit; allowed: [!@#];",
            20,
        );
        let Ok(policy) = policy else {
            unreachable!("rules should parse");
        };
        assert_eq!((policy.min_length, policy.max_length, policy.length), (8, 16, 16));
        assert_eq!(policy.required.len(), 3);
        assert!(policy.allowed.contains(&'!'));
        assert!(!policy.allowed.contains(&'$'));
    }

    #[test]
    fn rules_round_trip() {
        for rules in [
            "minlength: 8; maxlength: 16; required: lower; required: upper, digit; allowed: [-!@#]; max-consecutive: 2;",
            "minlength: 8; required: digit; required: [- !\"#$&'()*+,.:;<=>?@[^_`{|}~]]; allowed: lower, upper;",
            "minlength: 6; max-sequence: 2;",
        ] {
            let Ok(policy) = parse(rules, 20) else {
                unreachable!("rules should parse");
            };
            assert_eq!(parse(&policy.to_rules(), 20), Ok(policy), "{rules}");
        }
    }

    #[test]
    fn brackets_keep_commas() {
        let Ok(policy) = parse("required: [,-]; minlength: 4", 6) else {
            unreachable!("rules should parse");
        };
        assert_eq!(policy.required, vec![vec![',', '-']]);
    }

    #[test]
    fn rejects_bad_rules() {
        assert_eq!(
            parse("colour: blue", 20),
            Err(RuleError::Unknown("colour".into()))
        );
        assert_eq!(parse("minlength: 9; maxlength: 8", 20), Err(RuleError::Length));
        assert!(
            Policy::default()
                .without_ambiguous()
                .allowed
                .iter()
                .all(|c| *c != 'O')
        );
    }
}
