use vault_autofill::password::{Generator, Policy, PolicyInputs, PolicySource, resolve};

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

// 시스템이 가입 폼에서 비밀번호를 만들어 달라고 할 때 쓴다. 폼의 passwordrules가 가장 정확하고,
// 없으면 Apple이 넘긴 사이트 규칙, 그다음 Vault가 가진 사이트 규칙 순서다.
#[uniffi::export]
#[allow(clippy::needless_pass_by_value)]
pub fn generate_passwords(request: PasswordRequest) -> Result<Vec<GeneratedPassword>, CoreError> {
    let rules = request
        .rules
        .as_deref()
        .or(request.confirm_rules.as_deref())
        .filter(|r| !r.trim().is_empty());
    let resolved = resolve(&PolicyInputs {
        passwordrules: rules.or(request.quirks.as_deref()),
        host: request.host.as_deref(),
        ..PolicyInputs::default()
    });
    let mut rng = OsRng;
    let mut generator = Generator::new(&mut rng);
    let failed = |_| CoreError::Op("the random number source failed".into());
    let mut results = vec![GeneratedPassword {
        kind: GeneratedKind::Strong,
        value: generator
            .random(&resolved.policy)
            .map_err(failed)?
            .expose()
            .to_owned(),
    }];
    if let Some(policy) = alphanumeric(&resolved.policy, resolved.source == PolicySource::Default) {
        results.push(GeneratedPassword {
            kind: GeneratedKind::Alphanumeric,
            value: generator.random(&policy).map_err(failed)?.expose().to_owned(),
        });
    }
    // 단어 묶음은 규칙을 맞춰 만들 수 없어서, 사이트가 아무 규칙도 주지 않았을 때만 낸다.
    if resolved.source == PolicySource::Default {
        results.push(GeneratedPassword {
            kind: GeneratedKind::Passphrase,
            value: generator.memorable(3).map_err(failed)?.expose().to_owned(),
        });
    }
    Ok(results)
}

// 특수문자를 받지 않는 입력란을 위한 것. 사이트가 특수문자를 꼭 넣으라고 했으면 만들지 않는다.
// 규칙이 없을 때의 기본 정책은 Vault가 정한 것이라 특수문자 조건을 빼도 된다.
fn alphanumeric(policy: &Policy, ours: bool) -> Option<Policy> {
    let filtered = policy.required.iter().map(|set| {
        set.iter()
            .copied()
            .filter(char::is_ascii_alphanumeric)
            .collect::<Vec<_>>()
    });
    let required: Vec<Vec<char>> = if ours {
        filtered.filter(|set| !set.is_empty()).collect()
    } else {
        let all: Vec<Vec<char>> = filtered.collect();
        if all.iter().any(Vec::is_empty) {
            return None;
        }
        all
    };
    let allowed: Vec<char> = policy
        .allowed
        .iter()
        .copied()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    if allowed.len() == policy.allowed.len() {
        return None;
    }
    Some(Policy {
        required,
        allowed,
        ..policy.clone()
    })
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
