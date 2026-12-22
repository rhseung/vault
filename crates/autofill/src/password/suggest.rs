use rand_core::TryCryptoRng;
use serde::Serialize;
use vault_core::model::Secret;

use super::generate::{Generator, RngFailed};
use super::resolve::{PolicyInputs, PolicySource, resolve};
use super::rules::Policy;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SuggestionKind {
    Strong,
    Alphanumeric,
    Passphrase,
}

#[derive(Debug, Clone, Serialize)]
pub struct Suggestion {
    pub kind: SuggestionKind,
    pub value: Secret,
}

// 가입 폼에 내놓을 비밀번호들. 폼의 passwordrules가 가장 정확하고, 없으면 넘겨받은 규칙, 그다음 사이트 규칙 순서다.
pub fn suggest<R: TryCryptoRng + ?Sized>(
    inputs: &PolicyInputs<'_>,
    rng: &mut R,
) -> Result<Vec<Suggestion>, RngFailed> {
    let resolved = resolve(inputs);
    let mut generator = Generator::new(rng);
    let mut out = vec![Suggestion {
        kind: SuggestionKind::Strong,
        value: generator.random(&resolved.policy)?,
    }];
    if let Some(policy) = alphanumeric(&resolved.policy, resolved.source == PolicySource::Default) {
        out.push(Suggestion {
            kind: SuggestionKind::Alphanumeric,
            value: generator.random(&policy)?,
        });
    }
    // 단어 묶음은 규칙을 맞춰 만들 수 없어서, 사이트가 아무 규칙도 주지 않았을 때만 낸다.
    if resolved.source == PolicySource::Default {
        out.push(Suggestion {
            kind: SuggestionKind::Passphrase,
            value: generator.memorable(3)?,
        });
    }
    Ok(out)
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
