use std::io::{self, BufRead, Write};

use serde_json::{Value, json};
use vault_core::registry::{self, Access, Caller};
use vault_core::wire::{Request, Response};

use crate::client::Transport;

mod tools;

const PROTOCOL_VERSION: &str = "2025-06-18";

pub fn tool_name(op: &str) -> String {
    op.replace('.', "_")
}

fn agent_tools(get_secret: bool) -> Vec<Value> {
    let mut tools = vec![
        json!({
            "name": "list_secrets",
            "description": "List this project's secrets from vault.toml: name, description, policy and whether your grant covers them. Never returns values.",
            "inputSchema": { "type": "object", "properties": { "profile": { "type": "string" } } },
            "annotations": { "readOnlyHint": true },
        }),
        json!({
            "name": "run",
            "description": "Run a command with this project's secrets injected as environment variables. Values are masked in the returned output.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "command": { "type": "array", "items": { "type": "string" }, "minItems": 1 },
                    "profile": { "type": "string" },
                },
                "required": ["command"],
            },
        }),
        json!({
            "name": "login",
            "description": "Sign the browser you drive over Chrome DevTools in to the site it shows, after the person approves in Vault. Vault types the username, password and one-time code itself; you get back which fields were filled, never the values.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "site": { "type": "string", "description": "Host of the tab to sign in, when several are open" },
                    "item": { "type": "string", "description": "Item title or ID, when the site has several logins" },
                    "cdp": { "type": "string", "description": "Chrome DevTools address, default http://127.0.0.1:9222" },
                },
            },
        }),
        json!({
            "name": "request_secret",
            "description": "Ask the person to add a missing secret. They type it into Vault; you only learn that it was saved.",
            "inputSchema": {
                "type": "object",
                "properties": { "name": { "type": "string" }, "description": { "type": "string" } },
                "required": ["name"],
            },
        }),
        json!({
            "name": "request_access",
            "description": "Ask the person to let you use secrets outside your grant.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "secrets": { "type": "array", "items": { "type": "string" } },
                    "mode": { "type": "string", "enum": ["exec", "proxy", "read"] },
                    "reason": { "type": "string" },
                },
                "required": ["secrets"],
            },
        }),
    ];
    tools.push(json!({
        "name": "wait_for_approval",
        "description": "Wait up to timeout_seconds (at most 60) for the person to answer a request. Returns its status: pending, approved, denied or expired.",
        "inputSchema": {
            "type": "object",
            "properties": { "id": { "type": "string" }, "timeout_seconds": { "type": "integer", "minimum": 0, "maximum": 60 } },
            "required": ["id"],
        },
        "annotations": { "readOnlyHint": true },
    }));
    if get_secret {
        tools.push(json!({
            "name": "get_secret",
            "description": "Return the value of a secret whose policy is read and that your grant covers in read mode.",
            "inputSchema": {
                "type": "object",
                "properties": { "name": { "type": "string" }, "profile": { "type": "string" } },
                "required": ["name"],
            },
        }));
    }
    tools
}

pub fn tools(get_secret: bool) -> Value {
    let mut tools = agent_tools(get_secret);
    tools.extend(registry::ops().iter().map(|spec| {
        json!({
            "name": tool_name(spec.id),
            "description": spec.summary,
            "inputSchema": (spec.input_schema)(),
            "outputSchema": (spec.output_schema)(),
            "annotations": {
                "readOnlyHint": spec.access == Access::Read,
                "destructiveHint": spec.access == Access::Destroy,
            },
        })
    }));
    json!({ "tools": tools })
}

#[derive(Debug)]
pub struct Server<T> {
    transport: T,
    client: String,
    get_secret: bool,
}

impl<T: Transport> Server<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            client: "mcp".into(),
            get_secret: false,
        }
    }

    #[must_use]
    pub fn allow_get_secret(mut self, allow: bool) -> Self {
        self.get_secret = allow;
        self
    }

    fn caller(&self) -> Caller {
        Caller::Agent {
            name: self.client.clone(),
        }
    }

    fn send(&mut self, op: &str, input: Value) -> Result<Value, String> {
        let request = Request {
            op: op.into(),
            input,
            caller: self.caller(),
        };
        match self.transport.send(&request) {
            Ok(Response::Ok(value)) => Ok(value),
            Ok(response @ Response::NeedsApproval { .. }) => Err(approval_message(&response)),
            Ok(Response::Error { message, .. }) => Err(message),
            Err(_) => Err("vaultd is not running".into()),
        }
    }

    pub fn serve(&mut self, input: impl BufRead, mut output: impl Write) -> io::Result<()> {
        for line in input.lines() {
            let Ok(message) = serde_json::from_str::<Value>(&line?) else {
                continue;
            };
            if let Some(reply) = self.handle(&message) {
                serde_json::to_writer(&mut output, &reply)?;
                output.write_all(b"\n")?;
                output.flush()?;
            }
        }
        Ok(())
    }

    pub fn handle(&mut self, message: &Value) -> Option<Value> {
        let id = message.get("id")?.clone();
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        let result = match message.get("method").and_then(Value::as_str) {
            Some("initialize") => Ok(self.initialize(&params)),
            Some("ping") => Ok(json!({})),
            Some("tools/list") => Ok(tools(self.get_secret)),
            Some("tools/call") => Ok(self.call(&params)),
            _ => Err(json!({ "code": -32601, "message": "method not found" })),
        };
        Some(match result {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(error) => json!({ "jsonrpc": "2.0", "id": id, "error": error }),
        })
    }

    fn initialize(&mut self, params: &Value) -> Value {
        if let Some(name) = params.pointer("/clientInfo/name").and_then(Value::as_str) {
            name.clone_into(&mut self.client);
        }
        let version = params
            .get("protocolVersion")
            .and_then(Value::as_str)
            .unwrap_or(PROTOCOL_VERSION);
        json!({
            "protocolVersion": version,
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "vault", "version": env!("CARGO_PKG_VERSION") },
        })
    }

    fn call(&mut self, params: &Value) -> Value {
        let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
        let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
        if let Some(result) = self.agent_tool(name, &arguments) {
            return match result {
                Ok(value) => json!({
                    "content": [{ "type": "text", "text": value.to_string() }],
                    "structuredContent": value,
                }),
                Err(message) => tool_error(&message),
            };
        }
        let Some(spec) = registry::ops().iter().find(|spec| tool_name(spec.id) == name) else {
            return tool_error(&format!("no tool `{name}`"));
        };
        let request = Request {
            op: spec.id.to_owned(),
            input: params.get("arguments").cloned().unwrap_or_else(|| json!({})),
            caller: Caller::Agent {
                name: self.client.clone(),
            },
        };
        match self.transport.send(&request) {
            Ok(Response::Ok(value)) => json!({
                "content": [{ "type": "text", "text": value.to_string() }],
                "structuredContent": value,
            }),
            Ok(response @ Response::NeedsApproval { .. }) => tool_error(&approval_message(&response)),
            Ok(Response::Error { message, .. }) => tool_error(&message),
            Err(_) => tool_error("vaultd is not running"),
        }
    }
}

fn approval_message(response: &Response) -> String {
    match response {
        Response::NeedsApproval {
            message,
            id: Some(id),
            ..
        } => format!("{message}. Tell the person what you need, then call wait_for_approval with id {id}."),
        Response::NeedsApproval { message, .. } | Response::Error { message, .. } => message.clone(),
        Response::Ok(_) => String::new(),
    }
}

fn tool_error(message: &str) -> Value {
    json!({ "content": [{ "type": "text", "text": message }], "isError": true })
}

#[cfg(test)]
mod tests {
    use std::io;

    use serde_json::json;
    use vault_core::registry::Caller;
    use vault_core::wire::{Request, Response};

    use super::Server;
    use crate::client::Transport;

    #[derive(Default)]
    struct Recorder(Vec<Caller>);

    impl Transport for Recorder {
        fn send(&mut self, request: &Request) -> io::Result<Response> {
            self.0.push(request.caller.clone());
            Ok(Response::Ok(json!({ "id": "abc" })))
        }
    }

    #[test]
    fn lists_every_op_as_a_tool() {
        let tools = super::tools(false);
        let names: Vec<&str> = tools["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert!(names.contains(&"item_create") && names.contains(&"item_get"));
        assert!(names.contains(&"run") && names.contains(&"list_secrets"));
        assert!(!names.contains(&"get_secret"));
        assert!(super::tools(true).to_string().contains("get_secret"));
    }

    #[test]
    fn requests_go_to_the_daemon_as_the_agent() {
        let mut server = Server::new(Recorder::default());
        server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "clientInfo": { "name": "codex" } } }));
        let reply = server.handle(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "request_access", "arguments": { "secrets": ["A"] } } }));
        assert_eq!(
            reply.map(|r| r["result"]["structuredContent"]["requested"].clone()),
            Some(json!(true))
        );
        assert_eq!(server.transport.0, vec![Caller::Agent { name: "codex".into() }]);
        let hidden = server.handle(&json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "get_secret", "arguments": { "name": "A" } } }));
        assert_eq!(hidden.map(|r| r["result"]["isError"].clone()), Some(json!(true)));
    }

    #[test]
    fn calls_as_the_connected_agent() {
        let mut server = Server::new(Recorder::default());
        server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "clientInfo": { "name": "claude-code" } } }));
        let reply = server.handle(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "item_get", "arguments": { "id": "abc" } } }));
        assert_eq!(
            reply.map(|r| r["result"]["structuredContent"]["id"].clone()),
            Some(json!("abc"))
        );
        assert_eq!(
            server.transport.0,
            vec![Caller::Agent {
                name: "claude-code".into()
            }]
        );
    }

    #[test]
    fn ignores_notifications() {
        let mut server = Server::new(Recorder::default());
        assert!(
            server
                .handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
                .is_none()
        );
    }
}
