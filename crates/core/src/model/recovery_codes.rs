use serde::{Deserialize, Serialize};

use super::Secret;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryCode {
    pub code: Secret,
    #[serde(default)]
    pub used: bool,
}

// 복구 코드 필드 값은 `[{code, used}]` JSON이다. 합칠 때는 어느 기기에서든 쓴 코드를 쓴 것으로 둔다.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecoveryCodes(pub Vec<RecoveryCode>);

impl RecoveryCodes {
    pub fn from_value(value: &str) -> Self {
        if value.trim().is_empty() {
            return Self::default();
        }
        serde_json::from_str(value).map_or_default(Self)
    }

    pub fn to_value(&self) -> Secret {
        Secret::new(serde_json::to_string(&self.0).unwrap_or_default())
    }

    pub fn remaining(&self) -> usize {
        self.0.iter().filter(|c| !c.used).count()
    }

    // 사이트가 보여 준 목록을 그대로 붙여 넣어도 코드만 남긴다. 번호, 글머리표, 제목 줄은 뺀다.
    // 한 칸 띄어 쓴 것("1234 5678")은 코드 하나로, 쉼표, 탭, 두 칸 이상은 코드 사이로 본다.
    pub fn parse(text: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for line in text.lines() {
            let line = strip_marker(line.trim());
            if line.is_empty() || line.contains(':') || line.split_whitespace().count() > 4 {
                continue;
            }
            for token in split_codes(line) {
                let token = token.trim();
                let len = token.chars().filter(char::is_ascii_alphanumeric).count();
                let plain = token
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | ' '));
                if (4..=64).contains(&len) && plain && !out.iter().any(|c| c == token) {
                    out.push(token.to_owned());
                }
            }
        }
        out
    }

    pub fn replace(&mut self, codes: Vec<String>) {
        self.0 = codes
            .into_iter()
            .map(|code| RecoveryCode {
                code: Secret::new(code),
                used: false,
            })
            .collect();
    }

    pub fn append(&mut self, codes: Vec<String>) {
        for code in codes {
            if !self.0.iter().any(|c| c.code.expose() == code) {
                self.0.push(RecoveryCode {
                    code: Secret::new(code),
                    used: false,
                });
            }
        }
    }

    pub fn mark_used(&mut self, code: &str) -> bool {
        let wanted = normalize(code);
        match self.0.iter_mut().find(|c| normalize(c.code.expose()) == wanted) {
            Some(found) => {
                found.used = true;
                true
            }
            None => false,
        }
    }
}

fn normalize(code: &str) -> String {
    code.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn strip_marker(line: &str) -> &str {
    let line = line.trim_start_matches(['-', '*', '•', '·']).trim_start();
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    match line[digits..].chars().next() {
        Some('.' | ')') if digits > 0 && digits <= 2 => line[digits + 1..].trim_start(),
        _ => line,
    }
}

fn split_codes(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for part in line.split([',', '\t']) {
        let mut rest = part;
        while let Some(at) = rest.find("  ") {
            out.push(&rest[..at]);
            rest = rest[at..].trim_start();
        }
        out.push(rest);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::RecoveryCodes;

    #[test]
    fn parses_pasted_lists() {
        let github = "Recovery codes:\n1a2b3-c4d5e  f6g7h-i8j9k\nl0m1n-o2p3q\n";
        assert_eq!(
            RecoveryCodes::parse(github),
            ["1a2b3-c4d5e", "f6g7h-i8j9k", "l0m1n-o2p3q"]
        );
        let google = "1. 1234 5678\n2. 2345 6789\n- 3456 7890";
        assert_eq!(
            RecoveryCodes::parse(google),
            ["1234 5678", "2345 6789", "3456 7890"]
        );
        assert_eq!(
            RecoveryCodes::parse("aaaa1111, bbbb2222,aaaa1111"),
            ["aaaa1111", "bbbb2222"]
        );
        assert_eq!(
            RecoveryCodes::parse("Keep these somewhere safe and private"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn marks_codes_used_ignoring_spaces_and_case() {
        let mut codes = RecoveryCodes::default();
        codes.replace(vec!["1234 5678".into(), "ABCD-EFGH".into()]);
        assert!(codes.mark_used("12345678"));
        assert!(codes.mark_used("abcdefgh"));
        assert!(!codes.mark_used("nope"));
        assert_eq!(codes.remaining(), 0);
        let back = RecoveryCodes::from_value(codes.to_value().expose());
        assert_eq!(back, codes);
    }
}
