// Apple password-manager-resources의 passwordrules 문법:
// `minlength: 8; maxlength: 16; required: lower; required: upper, digit; allowed: [!@#]; max-consecutive: 2;`
// required 한 줄은 그 안의 종류 중 하나 이상을 뜻한다.

pub const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
pub const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";
pub const DIGIT: &str = "0123456789";
pub const SPECIAL: &str = "-~!@#$%^&*_+=`|(){}[:;\"'<>,.?]";
// 아무 정책이 없을 때 쓰는 특수문자. 셸·URL·따옴표에서 말썽이 적은 것만 고른다.
pub const SAFE_SPECIAL: &str = "-_!@#%*+=?";
const AMBIGUOUS: &str = "0O1lI|`'\"";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    pub min_length: usize,
    pub max_length: usize,
    pub required: Vec<Vec<char>>,
    pub allowed: Vec<char>,
    pub max_consecutive: Option<usize>,
}

impl Default for Policy {
    fn default() -> Self {
        let required: Vec<Vec<char>> = [LOWER, UPPER, DIGIT, SAFE_SPECIAL]
            .iter()
            .map(|set| set.chars().collect())
            .collect();
        Self {
            min_length: 20,
            max_length: 20,
            allowed: union(&required),
            required,
            max_consecutive: None,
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
        return Some(custom.chars().collect());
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

// 쉼표로 나눈다. [ ] 안의 쉼표는 문자다.
fn classes(value: &str) -> Result<Vec<char>, RuleError> {
    let mut out = Vec::new();
    let mut token = String::new();
    let mut in_brackets = false;
    for c in value.chars() {
        match c {
            '[' if !in_brackets => {
                in_brackets = true;
                token.push(c);
            }
            ']' if in_brackets => {
                in_brackets = false;
                token.push(c);
            }
            ',' if !in_brackets => {
                out.extend(class(&token).ok_or_else(|| RuleError::Unknown(token.trim().to_owned()))?);
                token.clear();
            }
            _ => token.push(c),
        }
    }
    if !token.trim().is_empty() {
        out.extend(class(&token).ok_or_else(|| RuleError::Unknown(token.trim().to_owned()))?);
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
    for rule in rules.split(';').map(str::trim).filter(|r| !r.is_empty()) {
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
    let length = default_length.clamp(min_length, max_length);
    Ok(Policy {
        min_length: length,
        max_length: length,
        required,
        allowed,
        max_consecutive,
    })
}

impl Policy {
    #[must_use]
    pub fn with_length(mut self, length: usize) -> Self {
        self.min_length = length.max(self.required.len());
        self.max_length = self.min_length;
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
        assert_eq!(policy.min_length, 16);
        assert_eq!(policy.required.len(), 3);
        assert!(policy.allowed.contains(&'!'));
        assert!(!policy.allowed.contains(&'$'));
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
