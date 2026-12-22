use serde_json::{Value, json};
use vault_core::autofill::agent_login::{self, APPROVAL_OP};
use vault_core::registry::{Caller, Env, OpError};
use vault_core::wire::{ErrorCode, Response};

use crate::approvals::{Pending, op_summary};
use crate::{Daemon, entropy, error, locked};

impl Daemon {
    pub(crate) fn login(&mut self, input: Value, caller: &Caller, now_ms: u64, seed: [u8; 16]) -> Response {
        if self.is_unlocked() && now_ms.saturating_sub(self.last_used_ms) > self.idle_lock_ms {
            self.lock();
        }
        if !self.is_unlocked() {
            self.unlock_requested = true;
            return locked();
        }
        self.last_used_ms = now_ms;
        let Some(claim) = input
            .get("claim")
            .and_then(Value::as_str)
            .filter(|c| c.len() >= 32)
            .map(str::to_owned)
        else {
            return error(ErrorCode::Input, "claim must be at least 32 characters");
        };
        let mut request = input;
        if let Value::Object(map) = &mut request {
            map.remove("claim");
        }
        let parsed: agent_login::Input = match serde_json::from_value(request.clone()) {
            Ok(parsed) => parsed,
            Err(e) => return error(ErrorCode::Input, &e.to_string()),
        };
        let env = self.login_env(caller.clone(), now_ms, seed, false);
        match agent_login::run(&self.state, &parsed, &env) {
            Err(OpError::NeedsApproval(_)) => {}
            Err(e) => return Response::from_error(&e),
            Ok(_) => return error(ErrorCode::Denied, "a sign-in always needs approval"),
        }
        let mut summary = op_summary(APPROVAL_OP, &request);
        if let Ok(item) = agent_login::chosen(&self.state, &parsed) {
            summary.insert("title".into(), json!(item.title));
        }
        let pending = Pending::Login {
            input: request,
            caller: caller.clone(),
            claim,
        };
        let id = self.ask(caller, pending, summary, now_ms, seed);
        Response::NeedsApproval {
            op: APPROVAL_OP.into(),
            message: "approve the sign-in in Vault".into(),
            id: Some(id),
        }
    }

    pub(crate) fn login_values(
        &mut self,
        input: Value,
        caller: Caller,
        now_ms: u64,
        seed: [u8; 16],
    ) -> Value {
        let parsed: agent_login::Input = match serde_json::from_value(input) {
            Ok(parsed) => parsed,
            Err(e) => return json!({ "error": e.to_string() }),
        };
        let env = self.login_env(caller, now_ms, seed, true);
        match agent_login::run(&self.state, &parsed, &env) {
            Ok(out) => serde_json::to_value(out).unwrap_or_else(|e| json!({ "error": e.to_string() })),
            Err(e) => json!({ "error": e.to_string() }),
        }
    }

    fn login_env(&mut self, caller: Caller, now_ms: u64, seed: [u8; 16], approved: bool) -> Env {
        Env {
            now_ms,
            device: self.clock.device().to_owned(),
            hlc: self.clock.tick(now_ms),
            seed,
            entropy: entropy(),
            caller,
            approved,
        }
    }
}
