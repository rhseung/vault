use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::grants::grant::glob;

// vault.toml의 [proxy]. 규칙에 없는 호스트는 막고, pass에 적은 호스트만 손대지 않고 그대로 잇는다.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proxy {
    #[serde(default)]
    pub rules: BTreeMap<String, Rule>,
    #[serde(default)]
    pub pass: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub secret: String,
    pub host: String,
    #[serde(default = "authorization")]
    pub header: String,
    #[serde(default = "bearer")]
    pub format: String,
    #[serde(default)]
    pub methods: Vec<String>,
    #[serde(default)]
    pub paths: Vec<String>,
}

fn authorization() -> String {
    "Authorization".to_owned()
}

fn bearer() -> String {
    "Bearer {}".to_owned()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    // TLS를 풀고 규칙대로 헤더를 바꾼다.
    Inject,
    // 풀지 않고 바이트만 잇는다.
    Pass,
    Block,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProxyError {
    #[error("proxy rule `{rule}` uses `{secret}`, which is not in [env]")]
    UnknownSecret { rule: String, secret: String },
    #[error("proxy rule `{0}` has a format without {{}}")]
    Format(String),
    #[error("proxy rule `{0}` needs a host")]
    Host(String),
}

impl Proxy {
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty() && self.pass.is_empty()
    }

    pub fn check<'a>(&self, mut secrets: impl FnMut(&str) -> bool + 'a) -> Result<(), ProxyError> {
        for (name, rule) in &self.rules {
            if rule.host.trim().is_empty() {
                return Err(ProxyError::Host(name.clone()));
            }
            if !rule.format.contains("{}") {
                return Err(ProxyError::Format(name.clone()));
            }
            if !secrets(&rule.secret) {
                return Err(ProxyError::UnknownSecret {
                    rule: name.clone(),
                    secret: rule.secret.clone(),
                });
            }
        }
        Ok(())
    }

    pub fn route(&self, host: &str) -> Route {
        let host = host.to_ascii_lowercase();
        if self.rules.values().any(|r| host_matches(&r.host, &host)) {
            Route::Inject
        } else if self.pass.iter().any(|p| host_matches(p, &host)) {
            Route::Pass
        } else {
            Route::Block
        }
    }

    pub fn secrets(&self) -> impl Iterator<Item = &str> {
        self.rules.values().map(|r| r.secret.as_str())
    }

    // 요청 하나에 맞는 규칙. 방법과 경로까지 맞아야 값을 넣는다.
    pub fn matching<'a>(
        &'a self,
        host: &'a str,
        method: &'a str,
        path: &'a str,
    ) -> impl Iterator<Item = &'a Rule> {
        let host = host.to_ascii_lowercase();
        self.rules.values().filter(move |rule| {
            host_matches(&rule.host, &host)
                && (rule.methods.is_empty() || rule.methods.iter().any(|m| m.eq_ignore_ascii_case(method)))
                && (rule.paths.is_empty() || rule.paths.iter().any(|p| glob(p, path_only(path))))
        })
    }
}

fn host_matches(pattern: &str, host: &str) -> bool {
    glob(&pattern.to_ascii_lowercase(), host)
}

fn path_only(target: &str) -> &str {
    target.split(['?', '#']).next().unwrap_or(target)
}

// 에이전트가 보낸 헤더에 가짜 값이 있으면 그 자리만 진짜로 바꾸고, 헤더가 없으면 format대로 만든다.
// 가짜 값이 없는 다른 값이 이미 있으면 에이전트가 직접 정한 것이므로 건드리지 않는다.
pub fn inject(headers: &mut Vec<(String, String)>, rule: &Rule, fake: &str, real: &str) -> bool {
    if let Some((_, value)) = headers
        .iter_mut()
        .find(|(name, _)| name.eq_ignore_ascii_case(&rule.header))
    {
        if value.contains(fake) {
            *value = value.replace(fake, real);
            return true;
        }
        return false;
    }
    headers.push((rule.header.clone(), rule.format.replace("{}", real)));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proxy() -> Proxy {
        toml::from_str(
            r#"
pass = ["api.anthropic.com", "*.npmjs.org"]

[rules.stripe]
secret = "STRIPE_SECRET_KEY"
host = "api.stripe.com"
methods = ["GET", "POST"]

[rules.github]
secret = "GITHUB_TOKEN"
host = "api.github.com"
header = "Authorization"
format = "token {}"
paths = ["/repos/*"]
"#,
        )
        .unwrap_or_default()
    }

    #[test]
    fn routes_rule_hosts_pass_hosts_and_blocks_the_rest() {
        let proxy = proxy();
        assert_eq!(proxy.route("api.stripe.com"), Route::Inject);
        assert_eq!(proxy.route("API.Stripe.com"), Route::Inject);
        assert_eq!(proxy.route("api.anthropic.com"), Route::Pass);
        assert_eq!(proxy.route("registry.npmjs.org"), Route::Pass);
        assert_eq!(proxy.route("evil.example"), Route::Block);
    }

    #[test]
    fn matches_method_and_path() {
        let proxy = proxy();
        assert_eq!(proxy.matching("api.stripe.com", "post", "/v1/charges").count(), 1);
        assert_eq!(
            proxy.matching("api.stripe.com", "DELETE", "/v1/charges").count(),
            0
        );
        assert_eq!(
            proxy.matching("api.github.com", "GET", "/repos/a/b?x=1").count(),
            1
        );
        assert_eq!(proxy.matching("api.github.com", "GET", "/user").count(), 0);
    }

    #[test]
    fn replaces_the_fake_or_adds_the_header() {
        let proxy = proxy();
        let rule = &proxy.rules["stripe"];
        let mut headers = vec![("authorization".to_owned(), "Bearer sk_fake".to_owned())];
        assert!(inject(&mut headers, rule, "sk_fake", "sk_real"));
        assert_eq!(headers[0].1, "Bearer sk_real");

        let mut headers = vec![("Host".to_owned(), "api.stripe.com".to_owned())];
        assert!(inject(&mut headers, &proxy.rules["github"], "x", "ghp_real"));
        assert_eq!(
            headers[1],
            ("Authorization".to_owned(), "token ghp_real".to_owned())
        );

        let mut headers = vec![("Authorization".to_owned(), "Bearer mine".to_owned())];
        assert!(!inject(&mut headers, rule, "sk_fake", "sk_real"));
        assert_eq!(headers[0].1, "Bearer mine");
    }

    #[test]
    fn checks_rules_against_env() {
        let proxy = proxy();
        assert!(
            proxy
                .check(|s| s == "STRIPE_SECRET_KEY" || s == "GITHUB_TOKEN")
                .is_ok()
        );
        assert_eq!(
            proxy.check(|s| s == "STRIPE_SECRET_KEY"),
            Err(ProxyError::UnknownSecret {
                rule: "github".into(),
                secret: "GITHUB_TOKEN".into()
            })
        );
    }
}
