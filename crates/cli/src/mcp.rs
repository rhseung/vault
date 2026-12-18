use std::io::{self, BufRead, Write};

use serde_json::{Value, json};
use vault_core::registry::{self, Access, Caller};
use vault_core::wire::{Request, Response};

use crate::client::Transport;

const PROTOCOL_VERSION: &str = "2025-06-18";

pub fn tool_name(op: &str) -> String {
    op.replace('.', "_")
}

pub fn tools() -> Value {
    let tools: Vec<Value> = registry::ops()
        .iter()
        .map(|spec| {
            json!({
                "name": tool_name(spec.id),
                "description": spec.summary,
                "inputSchema": (spec.input_schema)(),
                "outputSchema": (spec.output_schema)(),
                "annotations": {
                    "readOnlyHint": spec.access == Access::Read,
                    "destructiveHint": false,
                },
            })
        })
        .collect();
    json!({ "tools": tools })
}

#[derive(Debug)]
pub struct Server<T> {
    transport: T,
    client: String,
}

impl<T: Transport> Server<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            client: "mcp".into(),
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
            Some("tools/list") => Ok(tools()),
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
            Ok(Response::NeedsApproval { message, .. } | Response::Error { message, .. }) => {
                tool_error(&message)
            }
            Err(_) => tool_error("vaultd is not running"),
        }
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
        let tools = super::tools();
        let names: Vec<&str> = tools["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert!(names.contains(&"item_create") && names.contains(&"item_get"));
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
