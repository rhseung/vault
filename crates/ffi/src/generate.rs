use vault_autofill::password::rules::{DIGIT, LOWER, Policy, SAFE_SPECIAL, UPPER};
use vault_autofill::password::{PolicyInputs, Style, SuggestionKind, generate, suggest};

use crate::CoreError;
use crate::sync::OsRng;

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum GeneratedKind {
    Strong,
    Alphanumeric,
    Passphrase,
}

#[derive(Clone, uniffi::Record)]
pub struct GeneratedPassword {
    pub kind: GeneratedKind,
    pub value: String,
}

impl std::fmt::Debug for GeneratedPassword {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GeneratedPassword")
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Default, uniffi::Record)]
pub struct PasswordRequest {
    pub host: Option<String>,
    pub rules: Option<String>,
    pub confirm_rules: Option<String>,
    pub quirks: Option<String>,
}

// 시스템이 가입 폼에서 비밀번호를 만들어 달라고 할 때 쓴다.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn generate_passwords(request: PasswordRequest) -> Result<Vec<GeneratedPassword>, CoreError> {
    let rules = request
        .rules
        .as_deref()
        .or(request.confirm_rules.as_deref())
        .filter(|r| !r.trim().is_empty());
    let inputs = PolicyInputs {
        passwordrules: rules.or(request.quirks.as_deref()),
        host: request.host.as_deref(),
        ..PolicyInputs::default()
    };
    let suggestions =
        suggest(&inputs, &mut OsRng).map_err(|_| CoreError::Op("the random number source failed".into()))?;
    Ok(suggestions
        .into_iter()
        .map(|s| GeneratedPassword {
            kind: match s.kind {
                SuggestionKind::Strong => GeneratedKind::Strong,
                SuggestionKind::Alphanumeric => GeneratedKind::Alphanumeric,
                SuggestionKind::Passphrase => GeneratedKind::Passphrase,
            },
            value: s.value.expose().to_owned(),
        })
        .collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum GeneratorStyle {
    Random {
        length: u32,
        digits: bool,
        symbols: bool,
        avoid_ambiguous: bool,
    },
    Words {
        count: u32,
    },
    Pin {
        length: u32,
    },
}

// 비밀번호 만들기 창의 옵션. 영문 대소문자는 늘 넣고 숫자와 기호만 고른다.
#[uniffi::export]
pub fn generate_password(style: GeneratorStyle) -> Result<String, CoreError> {
    let style = match style {
        GeneratorStyle::Random {
            length,
            digits,
            symbols,
            avoid_ambiguous,
        } => {
            let mut sets = vec![LOWER, UPPER];
            if digits {
                sets.push(DIGIT);
            }
            if symbols {
                sets.push(SAFE_SPECIAL);
            }
            let required: Vec<Vec<char>> = sets.iter().map(|set| set.chars().collect()).collect();
            let policy = Policy {
                min_length: required.len(),
                allowed: required.concat(),
                required,
                ..Policy::default()
            }
            .with_length(length.clamp(8, 100) as usize);
            Style::Random(if avoid_ambiguous {
                policy.without_ambiguous()
            } else {
                policy
            })
        }
        GeneratorStyle::Words { count } => Style::Memorable {
            words: count.clamp(2, 12) as usize,
        },
        GeneratorStyle::Pin { length } => Style::Pin {
            length: length.clamp(4, 12) as usize,
        },
    };
    let value =
        generate(&style, &mut OsRng).map_err(|_| CoreError::Op("the random number source failed".into()))?;
    Ok(value.expose().to_owned())
}

#[cfg(test)]
mod tests {
    use super::{GeneratedKind, GeneratorStyle, PasswordRequest, generate_password, generate_passwords};

    #[test]
    fn offers_three_kinds_without_rules() {
        let results = generate_passwords(PasswordRequest::default()).unwrap_or_default();
        let kinds: Vec<_> = results.iter().map(|r| r.kind).collect();
        assert_eq!(
            kinds,
            [
                GeneratedKind::Strong,
                GeneratedKind::Alphanumeric,
                GeneratedKind::Passphrase
            ]
        );
        assert!(results[1].value.chars().all(|c| c.is_ascii_alphanumeric()));
        assert_eq!(results[0].value.chars().count(), 20);
    }

    #[test]
    fn follows_form_rules_and_skips_what_cannot_fit() {
        let results = generate_passwords(PasswordRequest {
            rules: Some("minlength: 10; maxlength: 12; required: digit; required: [!#];".into()),
            ..PasswordRequest::default()
        })
        .unwrap_or_default();
        assert_eq!(results.len(), 1);
        let value = &results[0].value;
        assert!((10..=12).contains(&value.chars().count()));
        assert!(value.chars().any(|c| c.is_ascii_digit()));
        assert!(value.chars().any(|c| c == '!' || c == '#'));
    }

    #[test]
    fn follows_generator_options() {
        let plain = GeneratorStyle::Random {
            length: 30,
            digits: false,
            symbols: false,
            avoid_ambiguous: true,
        };
        let value = generate_password(plain).unwrap_or_default();
        assert_eq!(value.chars().count(), 30);
        assert!(
            value
                .chars()
                .all(|c| c.is_ascii_alphabetic() && c != 'l' && c != 'I' && c != 'O')
        );
        let pin = generate_password(GeneratorStyle::Pin { length: 6 }).unwrap_or_default();
        assert!(pin.len() == 6 && pin.chars().all(|c| c.is_ascii_digit()));
        let words = generate_password(GeneratorStyle::Words { count: 4 }).unwrap_or_default();
        assert_eq!(words.split('-').count(), 4);
    }
}
