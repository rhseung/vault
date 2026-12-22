use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{passkey, site};
use crate::items::otp_code;
use crate::items::structured::text;
use crate::model::{Item, ItemId, Secret, State};
use crate::registry::{Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    /// The page the browser shows, read from the browser rather than from the agent.
    pub url: String,
    /// Item ID or title, when the site has more than one login.
    pub item: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub item: ItemId,
    pub title: String,
    pub user: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<Secret>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<Secret>,
}

pub const APPROVAL_OP: &str = "autofill.agent-login";

// `vault login`이 브라우저에 넣을 값. 레지스트리 동작이 아니라 데몬의 daemon.login만 부른다.
// 동작으로 올리면 MCP 도구와 CLI 명령이 생겨 값이 에이전트에게 그대로 돌아가기 때문이다.
// 사람이 매번 승인하고, 다른 사이트의 항목은 주지 않는다.
pub fn run(state: &State, input: &Input, env: &Env) -> Result<Output, OpError> {
    let item = chosen(state, input)?;
    passkey::verified(APPROVAL_OP, env)?;
    let password = text(item, "password");
    let code = otp_code::run(state, otp_code::Input { id: item.id.clone() }, env).ok();
    Ok(Output {
        item: item.id.clone(),
        title: item.title.clone(),
        user: text(item, "username").to_owned(),
        password: (!password.is_empty()).then(|| Secret::new(password)),
        code: code.map(|c| c.code),
    })
}

pub fn chosen<'a>(state: &'a State, input: &Input) -> Result<&'a Item, OpError> {
    let candidates: Vec<&Item> = site::logins(state, &input.url).collect();
    pick(&candidates, input.item.as_deref())
}

fn pick<'a>(candidates: &[&'a Item], wanted: Option<&str>) -> Result<&'a Item, OpError> {
    match wanted {
        Some(wanted) => candidates
            .iter()
            .find(|i| i.id.0 == wanted)
            .or_else(|| candidates.iter().find(|i| i.title.eq_ignore_ascii_case(wanted)))
            .copied()
            .ok_or_else(|| OpError::Unresolved(wanted.to_owned())),
        None => match candidates {
            [] => Err(OpError::Invalid("no login is saved for this site".into())),
            [one] => Ok(one),
            many => Err(OpError::Invalid(format!(
                "this site has several logins; pick one with item: {}",
                many.iter()
                    .map(|i| i.title.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        },
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::apply;
    use crate::model::State;
    use crate::registry::{Caller, Env, OpError};

    fn login(state: &mut State, title: &str, user: &str) {
        let fields = json!({
            "username": user,
            "password": "fake-password",
            "website": "github.com",
            "otp": "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP",
        });
        apply(
            state,
            &crate::items::create::SPEC,
            json!({ "type": "login", "title": title, "fields": fields }),
        );
    }

    #[test]
    fn an_agent_gets_the_site_login_only_after_approval() {
        let mut state = State::default();
        login(&mut state, "GitHub", "octo");
        let agent = Caller::Agent {
            name: "claude-code".into(),
        };
        let ask = |url: &str, approved: bool| {
            super::run(
                &state,
                &super::Input {
                    url: url.into(),
                    item: None,
                },
                &Env {
                    approved,
                    ..Env::fixed(agent.clone())
                },
            )
            .map(|o| serde_json::to_value(o).unwrap_or_default())
        };
        assert!(matches!(
            ask("https://github.com/login", false),
            Err(OpError::NeedsApproval(_))
        ));
        assert!(matches!(
            ask("https://evil.example/login", true),
            Err(OpError::Invalid(_))
        ));
        let out = ask("https://github.com/login", true).unwrap_or_default();
        assert_eq!(out["user"], "octo");
        assert_eq!(out["password"], "fake-password");
        assert_eq!(out["code"].as_str().map(str::len), Some(6));
    }

    #[test]
    fn several_logins_need_a_choice() {
        let mut state = State::default();
        login(&mut state, "GitHub", "octo");
        login(&mut state, "GitHub work", "octo-work");
        let env = Env {
            approved: true,
            ..Env::fixed(Caller::Human)
        };
        let run = |item: Option<&str>| {
            super::run(
                &state,
                &super::Input {
                    url: "https://github.com".into(),
                    item: item.map(str::to_owned),
                },
                &env,
            )
            .map(|o| serde_json::to_value(o).unwrap_or_default())
        };
        assert!(matches!(run(None), Err(OpError::Invalid(_))));
        let out = run(Some("github work")).unwrap_or_default();
        assert_eq!(out["user"], "octo-work");
    }
}
