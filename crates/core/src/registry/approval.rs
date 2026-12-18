use serde::Serialize;

use super::Caller;

// 입력은 담지 않는다. 승인 요청은 아이폰과 워치로 가고, 입력에는 시크릿 값이 들어 있을 수 있다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApprovalRequest {
    pub op: String,
    pub caller: Caller,
}
