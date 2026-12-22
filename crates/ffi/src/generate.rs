use vault_autofill::password::{PolicyInputs, SuggestionKind, suggest};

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

#[cfg(test)]
mod tests {
    use super::{GeneratedKind, PasswordRequest, generate_passwords};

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
}
