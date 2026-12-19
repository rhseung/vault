use super::hints::{self, Constraints};
use super::rules::{DEFAULT_LENGTH, Policy, parse};
use super::sites;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicySource {
    Saved,
    Attribute,
    Site,
    Field,
    Text,
    Default,
}

#[derive(Debug, Clone, Default)]
pub struct PolicyInputs<'a> {
    pub saved: Option<&'a str>,
    pub passwordrules: Option<&'a str>,
    pub host: Option<&'a str>,
    pub min_length: Option<usize>,
    pub max_length: Option<usize>,
    pub pattern: Option<&'a str>,
    pub text: Option<&'a str>,
    pub username: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub policy: Policy,
    pub source: PolicySource,
}

// 위의 출처가 있으면 그것을 정책으로 삼는다. 입력란 속성은 브라우저가 실제로 막는 한계라 어느 출처든 마지막에 덧씌운다.
#[must_use]
pub fn resolve(inputs: &PolicyInputs<'_>) -> Resolved {
    let field = Constraints::from_field(inputs.min_length, inputs.max_length, inputs.pattern);
    let text = inputs.text.map_or_default(hints::read);
    let rules = |r: Option<&str>| {
        r.map(str::trim)
            .filter(|r| !r.is_empty())
            .and_then(|r| parse(r, DEFAULT_LENGTH).ok())
    };
    let (policy, source, extra) = if let Some(policy) = rules(inputs.saved) {
        (policy, PolicySource::Saved, Constraints::default())
    } else if let Some(policy) = rules(inputs.passwordrules) {
        (policy, PolicySource::Attribute, Constraints::default())
    } else if let Some(policy) = rules(inputs.host.and_then(sites::rules_for)) {
        (policy, PolicySource::Site, Constraints::default())
    } else if !text.is_empty() {
        (Policy::default(), PolicySource::Text, text.clone())
    } else if !field.is_empty() {
        (Policy::default(), PolicySource::Field, Constraints::default())
    } else {
        (Policy::default(), PolicySource::Default, Constraints::default())
    };
    // 안내문이 금지한 아이디 포함, 연속 문자는 위 출처가 몰라도 지킨다.
    let bans = Constraints {
        forbidden: text.forbidden,
        max_consecutive: text.max_consecutive,
        max_sequence: text.max_sequence,
        avoid_username: text.avoid_username,
        ..Constraints::default()
    };
    let mut layered = extra;
    layered.merge(bans);
    layered.merge(field);
    Resolved {
        policy: layered.apply(policy, inputs.username),
        source,
    }
}

// 제출 뒤 "비밀번호 형식이 맞지 않습니다" 같은 오류를 읽어 정책을 고친다. 읽을 것이 없으면 None.
#[must_use]
pub fn reinterpret(error: &str, policy: &Policy, username: Option<&str>) -> Option<Policy> {
    let constraints = hints::read(error);
    if constraints.is_empty() {
        return None;
    }
    let fixed = constraints.apply(policy.clone(), username);
    (fixed != *policy).then_some(fixed)
}

#[cfg(test)]
mod tests {
    use super::{PolicyInputs, PolicySource, reinterpret, resolve};
    use crate::password::Policy;

    #[test]
    fn follows_the_documented_order() {
        let all = PolicyInputs {
            saved: Some("minlength: 10; maxlength: 10; required: digit;"),
            passwordrules: Some("minlength: 12; required: upper;"),
            host: Some("163.com"),
            max_length: Some(30),
            text: Some("8~16자"),
            ..PolicyInputs::default()
        };
        assert_eq!(resolve(&all).source, PolicySource::Saved);
        let attr = PolicyInputs {
            saved: None,
            ..all.clone()
        };
        assert_eq!(resolve(&attr).source, PolicySource::Attribute);
        let site = PolicyInputs {
            passwordrules: Some("nonsense: 1"),
            ..attr.clone()
        };
        let resolved = resolve(&site);
        assert_eq!(resolved.source, PolicySource::Site);
        assert_eq!(resolved.policy.max_length, 16);
        let text = PolicyInputs {
            host: Some("example.invalid"),
            ..site.clone()
        };
        let resolved = resolve(&text);
        assert_eq!(resolved.source, PolicySource::Text);
        assert_eq!((resolved.policy.min_length, resolved.policy.length), (8, 16));
        let field = PolicyInputs {
            text: None,
            ..text.clone()
        };
        let resolved = resolve(&field);
        assert_eq!(
            (resolved.source, resolved.policy.max_length),
            (PolicySource::Field, 30)
        );
        assert_eq!(resolve(&PolicyInputs::default()).source, PolicySource::Default);
    }

    #[test]
    fn field_limits_override_site_rules() {
        let inputs = PolicyInputs {
            passwordrules: Some("minlength: 20; required: lower;"),
            max_length: Some(12),
            text: Some("아이디를 포함할 수 없습니다."),
            username: Some("rhseung"),
            ..PolicyInputs::default()
        };
        let policy = resolve(&inputs).policy;
        assert_eq!(policy.length, 12);
        assert_eq!(policy.avoid, vec!["rhseung".to_owned()]);
    }

    #[test]
    fn reads_submit_errors() {
        let policy = Policy::default();
        let Some(fixed) = reinterpret("비밀번호는 16자 이하로 입력해 주세요.", &policy, None)
        else {
            unreachable!("the error names a limit");
        };
        assert_eq!(fixed.length, 16);
        assert!(reinterpret("잠시 후 다시 시도해 주세요.", &policy, None).is_none());
    }
}
