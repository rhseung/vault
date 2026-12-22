use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::{passkey, rule, site};
use crate::items::otp_code;
use crate::items::structured::text;
use crate::model::{ItemId, Secret, State};
use crate::registry::{Env, OpError};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Want {
    #[default]
    Login,
    Code,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    // 확장이 페이지가 아니라 브라우저가 알려 준 탭 주소를 넣는다.
    pub url: String,
    pub item: ItemId,
    #[serde(default)]
    pub want: Want,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub user: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<Secret>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<Secret>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remaining_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub period: Option<u64>,
    // 아이디와 비밀번호를 넣은 뒤 폼을 제출할지.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub submit: bool,
}

// 확장에 값을 줄 때마다 맥 앱이 Touch ID로 확인한다. 다른 사이트의 항목은 승인과 상관없이 주지 않는다.
#[query(
    id = "autofill.site-fill",
    summary = "Hand a page the login or one-time code it was saved for, after Touch ID",
    access = "reveal"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Output, OpError> {
    let item = site::logins(state, &input.url)
        .find(|i| i.id == input.item)
        .ok_or_else(|| OpError::NotFound(input.item.clone()))?;
    passkey::verified("autofill.site-fill", env)?;
    let user = text(item, "username").to_owned();
    match input.want {
        Want::Login => {
            let password = text(item, "password");
            Ok(Output {
                user,
                password: (!password.is_empty()).then(|| Secret::new(password)),
                code: None,
                remaining_seconds: None,
                period: None,
                submit: site::autosubmit(item, &input.url).unwrap_or_else(|| rule::autosubmit(state)),
            })
        }
        Want::Code => {
            let code = otp_code::run(state, otp_code::Input { id: item.id.clone() }, env)?;
            Ok(Output {
                user,
                password: None,
                code: Some(code.code),
                remaining_seconds: Some(code.remaining_seconds),
                period: Some(code.period),
                submit: false,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::apply;
    use crate::model::State;
    use crate::registry::{Caller, Env, OpError};

    #[test]
    fn gives_values_only_to_the_same_site_after_approval() {
        let mut state = State::default();
        let fields = json!({
            "username": "octo",
            "password": "fake-password",
            "website": "github.com",
            "otp": "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP",
        });
        let made = apply(
            &mut state,
            &crate::items::create::SPEC,
            json!({ "type": "login", "title": "GitHub", "fields": fields }),
        );
        let id = made.map_or_default(|o| o["id"].clone());
        let ask = |url: &str, want: &str, approved: bool| {
            super::SPEC.run(
                &state,
                json!({ "url": url, "item": id, "want": want }),
                &Env {
                    approved,
                    ..Env::fixed(Caller::Human)
                },
            )
        };
        assert!(matches!(
            ask("https://github.com/login", "login", false),
            Err(OpError::NeedsApproval(_))
        ));
        assert!(matches!(
            ask("https://evil.example", "login", true),
            Err(OpError::NotFound(_))
        ));
        let login = ask("https://github.com/login", "login", true).map(|o| o.output);
        assert_eq!(
            login.as_ref().ok().map(|o| o["password"].clone()),
            Some(json!("fake-password"))
        );
        let code = ask("https://github.com/login", "code", true).map(|o| o.output);
        assert_eq!(code.ok().and_then(|o| o["code"].as_str().map(str::len)), Some(6));
    }
}
