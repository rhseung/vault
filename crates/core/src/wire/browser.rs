use serde_json::{Value, json};

use super::Request;
use crate::registry::Caller;

// 확장이 부를 수 있는 동작. 값을 돌려주는 동작은 맥 앱이 Touch ID로 확인한 뒤에만 답하는 것만 둔다.
pub const ALLOWED: &[&str] = &[
    "daemon.status",
    "daemon.unlock",
    "daemon.lock",
    "daemon.fill-candidates",
    "daemon.fill",
    "daemon.password",
    "item.list",
    "autofill.rules",
    "autofill.learn",
    "autofill.ignore",
    "autofill.forget",
    // 패스키는 데몬이 승인 창(Touch ID)을 띄운 뒤에만 서명한다. 확장은 승인 결과를 기다려 받는다.
    "autofill.passkey-create",
    "autofill.passkey-get",
    "daemon.approval",
    "autofill.site-accounts",
    "autofill.site-fill",
    "autofill.save-login",
    "autofill.save-offer",
    "autofill.never-save",
    // 화면 QR: 탭에서 읽은 otpauth 주소를 항목에 붙인다. 코드는 돌려주지 않는다.
    "item.otp-match",
    "item.otp-set",
    // 팝업 목록에서 아무 항목의 칸을 복사한다. 이름 목록은 값이 없고, 값은 맥에서 Touch ID를 거친 뒤에만 준다.
    "autofill.provider-texts",
    "autofill.item-copy",
];

#[derive(Debug)]
pub enum Route {
    Reply(Value),
    Daemon(Request),
}

#[must_use]
pub fn error(code: &str, message: &str) -> Value {
    json!({ "error": { "code": code, "message": message } })
}

#[must_use]
pub fn route(message: &Value) -> Route {
    let op = message.get("op").and_then(Value::as_str).unwrap_or_default();
    if op == "host.ping" {
        return Route::Reply(json!({ "ok": { "host": env!("CARGO_PKG_VERSION") } }));
    }
    if !ALLOWED.contains(&op) {
        return Route::Reply(error(
            "denied",
            &format!("`{op}` is not available to the extension"),
        ));
    }
    // 잠금 해제는 앱에 Touch ID를 띄워 달라는 요청만 보낸다. 키는 확장을 거치지 않는다.
    let input = if op == "daemon.unlock" {
        json!({})
    } else {
        message.get("input").cloned().unwrap_or(Value::Null)
    };
    // 호출자는 확장이 정하지 않는다. 확장을 거친 요청은 사람의 요청으로만 보낸다.
    Route::Daemon(Request {
        op: op.to_owned(),
        input,
        caller: Caller::Human,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Route, route};
    use crate::registry::Caller;

    #[test]
    fn answers_ping_without_the_app() {
        assert!(
            matches!(route(&json!({ "op": "host.ping" })), Route::Reply(r) if r["ok"]["host"].is_string())
        );
    }

    #[test]
    fn refuses_ops_outside_the_list() {
        let routed = route(&json!({ "op": "item.reveal", "input": { "id": "a" } }));
        assert!(matches!(routed, Route::Reply(reply) if reply["error"]["code"] == "denied"));
    }

    #[test]
    fn unlock_never_carries_keys() {
        let routed = route(&json!({ "op": "daemon.unlock", "input": { "root_key": "AAAA" } }));
        assert!(
            matches!(routed, Route::Daemon(request) if request.input == json!({}) && request.caller == Caller::Human)
        );
    }
}
