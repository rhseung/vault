use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use crate::model::State;
use crate::registry::{Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    // ProcessInfo.operatingSystemVersion, 예: "27.2"
    pub os: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub name: String,
    pub settings_url: String,
}

#[query(
    id = "autofill.universal-permission",
    summary = "Name the macOS privacy setting the autofill helper needs",
    access = "read"
)]
pub fn run(_state: &State, input: Input, _env: &Env) -> Result<Output, OpError> {
    let mut parts = input.os.trim().split('.').map(str::parse::<u32>);
    let major = parts
        .next()
        .and_then(Result::ok)
        .ok_or_else(|| OpError::Invalid(format!("`{}` is not a macOS version", input.os)))?;
    let minor = parts.next().and_then(Result::ok).unwrap_or(0);
    // macOS 27에서 손쉬운 사용 권한이 둘로 나뉘며 이름이 두 번 바뀌었다(product.md 4.2).
    let name = match (major, minor) {
        (..=26, _) => "손쉬운 사용",
        (27, ..=2) => "Device Control and Data Access",
        _ => "System and App Protection Override",
    };
    Ok(Output {
        name: name.into(),
        settings_url: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility".into(),
    })
}
