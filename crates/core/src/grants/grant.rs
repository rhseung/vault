use serde::{Deserialize, Serialize};

use crate::registry::AgentPolicy;

pub const DAY_MS: u64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    pub id: String,
    pub project: String,
    pub agent: String,
    pub secrets: Vec<String>,
    pub modes: Vec<AgentPolicy>,
    #[serde(default)]
    pub commands: Vec<String>,
    pub created_ms: u64,
    pub expires_ms: Option<u64>,
    // 승인 창의 "이번만": 한 번 쓰면 데몬이 지운다.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub once: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Use<'a> {
    pub project: &'a str,
    pub agent: &'a str,
    pub secret: &'a str,
    // vault.toml에 적힌 그 시크릿의 정책. 요청 방식이 이보다 넓으면 grant가 있어도 막는다.
    pub policy: AgentPolicy,
    pub mode: AgentPolicy,
    pub command: Option<&'a str>,
}

impl Grant {
    pub fn is_active(&self, now_ms: u64) -> bool {
        self.expires_ms.is_none_or(|end| now_ms < end)
    }

    pub fn covers(&self, wanted: &Use<'_>, now_ms: u64) -> bool {
        self.is_active(now_ms)
            && self.project == wanted.project
            && self.agent == wanted.agent
            && self.modes.contains(&wanted.mode)
            && self.secrets.iter().any(|p| glob(p, wanted.secret))
            && (wanted.mode != AgentPolicy::Exec
                || self.commands.is_empty()
                || wanted
                    .command
                    .is_some_and(|c| self.commands.iter().any(|p| glob(p, c))))
    }
}

// 정책이 허락하는 가장 넓은 방식: read ⊃ exec ⊃ proxy. deny는 아무것도 허락하지 않는다.
pub fn policy_allows(policy: AgentPolicy, mode: AgentPolicy) -> bool {
    let rank = |p| match p {
        AgentPolicy::Deny => 0,
        AgentPolicy::Proxy => 1,
        AgentPolicy::Exec => 2,
        AgentPolicy::Read => 3,
    };
    mode != AgentPolicy::Deny && rank(mode) <= rank(policy)
}

pub fn allowed(grants: &[Grant], wanted: &Use<'_>, now_ms: u64) -> bool {
    policy_allows(wanted.policy, wanted.mode) && grants.iter().any(|g| g.covers(wanted, now_ms))
}

pub fn glob(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    let [first, middle @ .., last] = parts.as_slice() else {
        return pattern == text;
    };
    let Some(mut rest) = text.strip_prefix(first) else {
        return false;
    };
    for part in middle {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

pub fn parse_duration(text: &str) -> Option<Option<u64>> {
    if text == "until-revoked" {
        return Some(None);
    }
    let (number, unit) = text.split_at(text.find(|c: char| !c.is_ascii_digit())?);
    let n: u64 = number.parse().ok()?;
    let ms = match unit {
        "m" => 60 * 1000,
        "h" => 60 * 60 * 1000,
        "d" => DAY_MS,
        "w" => 7 * DAY_MS,
        _ => return None,
    };
    n.checked_mul(ms).map(Some)
}

#[cfg(test)]
mod tests {
    use super::{DAY_MS, Grant, Use, allowed, glob, parse_duration};
    use crate::registry::AgentPolicy;

    fn grant() -> Grant {
        Grant {
            id: "g".into(),
            project: "/p".into(),
            agent: "claude-code".into(),
            secrets: vec!["STRIPE_*".into(), "DATABASE_URL".into()],
            modes: vec![AgentPolicy::Exec],
            commands: vec!["pnpm *".into()],
            created_ms: 0,
            expires_ms: Some(30 * DAY_MS),
            once: false,
        }
    }

    fn wanted(secret: &str) -> Use<'_> {
        Use {
            project: "/p",
            agent: "claude-code",
            secret,
            policy: AgentPolicy::Exec,
            mode: AgentPolicy::Exec,
            command: Some("pnpm dev"),
        }
    }

    #[test]
    fn globs() {
        assert!(glob("STRIPE_*", "STRIPE_SECRET_KEY"));
        assert!(glob("*_KEY", "STRIPE_SECRET_KEY"));
        assert!(glob("a*b*c", "aXbYc"));
        assert!(!glob("a*b*c", "aXcYb"));
        assert!(glob("X", "X") && !glob("X", "XY"));
    }

    #[test]
    fn covers_only_inside_the_grant() {
        let grants = [grant()];
        assert!(allowed(&grants, &wanted("STRIPE_SECRET_KEY"), 1));
        assert!(!allowed(&grants, &wanted("OPENAI_API_KEY"), 1));
        assert!(!allowed(&grants, &wanted("DATABASE_URL"), 31 * DAY_MS));
        let other_agent = Use {
            agent: "codex",
            ..wanted("DATABASE_URL")
        };
        assert!(!allowed(&grants, &other_agent, 1));
        let other_command = Use {
            command: Some("sh -c env"),
            ..wanted("DATABASE_URL")
        };
        assert!(!allowed(&grants, &other_command, 1));
        let read = Use {
            mode: AgentPolicy::Read,
            policy: AgentPolicy::Read,
            ..wanted("DATABASE_URL")
        };
        assert!(!allowed(&grants, &read, 1));
        let proxied = Use {
            policy: AgentPolicy::Proxy,
            ..wanted("DATABASE_URL")
        };
        assert!(!allowed(&grants, &proxied, 1));
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("30d"), Some(Some(30 * DAY_MS)));
        assert_eq!(parse_duration("until-revoked"), Some(None));
        assert_eq!(parse_duration("soon"), None);
    }
}
