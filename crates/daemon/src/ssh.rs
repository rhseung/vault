use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Map, Value, json};
use vault_core::model::ItemId;
use vault_core::registry::Caller;
use vault_core::ssh::key;
use vault_core::wire::{ErrorCode, Response};

use crate::approvals::Pending;
use crate::{Daemon, error, locked};

impl Daemon {
    pub(crate) fn ssh_control(
        &mut self,
        op: &str,
        input: &Value,
        caller: &Caller,
        now_ms: u64,
        seed: [u8; 16],
    ) -> Option<Response> {
        let response = match op {
            "ssh.keys" => self.ssh_keys(now_ms),
            "ssh.sign" => self.ssh_sign(input, caller, now_ms, seed),
            _ => return None,
        };
        Some(response.map_or_else(|r| r, Response::Ok))
    }

    fn ssh_ready(&mut self, now_ms: u64) -> Result<(), Response> {
        if self.is_unlocked() && now_ms.saturating_sub(self.last_used_ms) > self.idle_lock_ms {
            self.lock();
        }
        if !self.is_unlocked() {
            // 에이전트 요청이 오면 앱이 Touch ID를 띄우게 한다.
            self.unlock_requested = true;
            return Err(locked());
        }
        self.last_used_ms = now_ms;
        Ok(())
    }

    fn ssh_keys(&mut self, now_ms: u64) -> Result<Value, Response> {
        self.ssh_ready(now_ms)?;
        let keys: Vec<Value> = key::list(&self.state)
            .into_iter()
            .map(|k| {
                json!({
                    "item": k.item,
                    "title": k.title,
                    "key": STANDARD.encode(&k.blob),
                    "comment": k.comment,
                    "fingerprint": k.fingerprint,
                })
            })
            .collect();
        Ok(json!({ "keys": keys }))
    }

    fn ssh_sign(
        &mut self,
        input: &Value,
        caller: &Caller,
        now_ms: u64,
        seed: [u8; 16],
    ) -> Result<Value, Response> {
        self.ssh_ready(now_ms)?;
        let decode = |name: &str| {
            input
                .get(name)
                .and_then(Value::as_str)
                .and_then(|v| STANDARD.decode(v).ok())
                .ok_or_else(|| error(ErrorCode::Input, &format!("{name} must be base64")))
        };
        let blob = decode("key")?;
        let data = decode("data")?;
        let flags = input
            .get("flags")
            .and_then(Value::as_u64)
            .and_then(|f| u32::try_from(f).ok())
            .unwrap_or(0);
        let item = key::find(&self.state, &blob)
            .ok_or_else(|| error(ErrorCode::NotFound, "no SSH key item with that public key"))?;
        let (id, title) = (item.id.0.clone(), item.title.clone());
        if self.ssh_allowed.get(&id).is_some_and(|end| now_ms < *end) {
            return Ok(self.ssh_signature(&id, &data, flags));
        }
        let mut summary = Map::new();
        summary.insert("item".into(), json!(id));
        summary.insert("title".into(), json!(title));
        if let Some(Value::String(client)) = input.get("client") {
            summary.insert("client".into(), json!(client));
        }
        let pending = Pending::Sign {
            item: id,
            data,
            flags,
        };
        let id = self.ask(caller, pending, summary, now_ms, seed);
        Err(Response::NeedsApproval {
            op: "daemon.ssh.sign".into(),
            message: format!("approve signing with {title} in Vault"),
            id: Some(id),
        })
    }

    pub(crate) fn ssh_signature(&self, item: &str, data: &[u8], flags: u32) -> Value {
        let Some(item) = self.state.item(&ItemId(item.to_owned())) else {
            return json!({ "error": "the SSH key item is gone" });
        };
        match key::sign(item, data, flags) {
            Ok(signature) => json!({ "signature": STANDARD.encode(signature) }),
            Err(e) => json!({ "error": e.to_string() }),
        }
    }
}
