pub mod browser;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::registry::{ApprovalRequest, Caller, OpError};

#[derive(Debug, Serialize, Deserialize)]
pub struct Request {
    pub op: String,
    #[serde(default)]
    pub input: Value,
    // 호출자 판별(audit token, 코드 서명, 부모 프로세스)이 들어오면 데몬이 이 값을 덮어쓴다.
    pub caller: Caller,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Response {
    Ok(Value),
    Error {
        code: ErrorCode,
        message: String,
    },
    NeedsApproval {
        op: String,
        message: String,
        // `vault approval wait <id>`로 기다릴 승인. 데몬이 요청을 남겼을 때만 있다.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorCode {
    UnknownOp,
    Input,
    NotFound,
    Denied,
    Locked,
    Internal,
}

impl Response {
    pub fn from_error(error: &OpError) -> Self {
        let message = error.to_string();
        let code = match error {
            OpError::NeedsApproval(ApprovalRequest { op, .. }) => {
                return Self::NeedsApproval {
                    op: op.clone(),
                    message,
                    id: None,
                };
            }
            OpError::Input
            | OpError::UnknownItemType(_)
            | OpError::UnknownField { .. }
            | OpError::Ambiguous(_)
            | OpError::Invalid(_) => ErrorCode::Input,
            OpError::NotFound(_) | OpError::Unresolved(_) => ErrorCode::NotFound,
            OpError::Denied { .. } => ErrorCode::Denied,
            OpError::Output => ErrorCode::Internal,
        };
        Self::Error { code, message }
    }
}

pub fn default_socket(home: &Path) -> PathBuf {
    home.join(".vault").join("vaultd.sock")
}

pub fn default_ssh_socket(home: &Path) -> PathBuf {
    home.join(".vault").join("ssh-agent.sock")
}
