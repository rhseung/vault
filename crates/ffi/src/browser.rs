use serde_json::Value;
use vault_core::wire::browser::{self, Route};

#[derive(Debug, uniffi::Record)]
pub struct BrowserRoute {
    pub reply: Option<String>,
    pub request: Option<String>,
}

// Safari 확장도 Chromium 네이티브 호스트와 같은 허용 목록을 거치도록 판단을 코어에 둔다.
#[uniffi::export]
#[must_use]
pub fn browser_route(message: &str) -> BrowserRoute {
    let routed = match serde_json::from_str::<Value>(message) {
        Ok(message) => browser::route(&message),
        Err(_) => Route::Reply(browser::error("input", "message is not JSON")),
    };
    match routed {
        Route::Reply(reply) => BrowserRoute {
            reply: Some(reply.to_string()),
            request: None,
        },
        Route::Daemon(request) => BrowserRoute {
            reply: None,
            request: serde_json::to_string(&request).ok(),
        },
    }
}
