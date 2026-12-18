use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use vault_core::model::{Clock, State};
use vault_core::registry::{self, Env};
use vault_core::wire::{ErrorCode, Request, Response};

#[derive(Debug)]
pub struct Daemon {
    state: State,
    clock: Clock,
}

impl Daemon {
    pub fn new(device: impl Into<String>) -> Self {
        Self {
            state: State::default(),
            clock: Clock::new(device),
        }
    }

    pub fn handle(&mut self, request: Request, now_ms: u64, seed: [u8; 16]) -> Response {
        let Some(spec) = registry::op(&request.op) else {
            return Response::Error {
                code: ErrorCode::UnknownOp,
                message: format!("no op `{}`", request.op),
            };
        };
        let env = Env {
            now_ms,
            device: self.clock.device().to_owned(),
            hlc: self.clock.tick(now_ms),
            seed,
            caller: request.caller,
            approved: false,
        };
        match spec.run(&self.state, request.input, &env) {
            Ok(outcome) => {
                for effect in &outcome.effects {
                    self.state.apply(effect);
                }
                Response::Ok(outcome.output)
            }
            Err(error) => Response::from_error(&error),
        }
    }

    pub fn serve(&mut self, socket: &Path) -> io::Result<()> {
        if let Some(dir) = socket.parent() {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)?;
        }
        match std::fs::remove_file(socket) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let listener = UnixListener::bind(socket)?;
        for stream in listener.incoming() {
            self.session(stream?)?;
        }
        Ok(())
    }

    fn session(&mut self, stream: UnixStream) -> io::Result<()> {
        let mut writer = stream.try_clone()?;
        for line in BufReader::new(stream).lines() {
            let response = match serde_json::from_str::<Request>(&line?) {
                Ok(request) => self.handle(request, now_ms(), seed()?),
                Err(_) => Response::Error {
                    code: ErrorCode::Input,
                    message: "malformed request".into(),
                },
            };
            serde_json::to_writer(&mut writer, &response)?;
            writer.write_all(b"\n")?;
        }
        Ok(())
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn seed() -> io::Result<[u8; 16]> {
    let mut seed = [0; 16];
    getrandom::fill(&mut seed).map_err(io::Error::other)?;
    Ok(seed)
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use vault_core::registry::Caller;
    use vault_core::wire::{Request, Response};

    use super::Daemon;

    #[test]
    fn applies_effects_between_requests() {
        let mut daemon = Daemon::new("test");
        let create = Request {
            op: "item.create".into(),
            input: json!({ "type": "login", "title": "GitHub" }),
            caller: Caller::Human,
        };
        let Response::Ok(created) = daemon.handle(create, 1, [7; 16]) else {
            unreachable!("create failed")
        };
        let get = Request {
            op: "item.get".into(),
            input: created,
            caller: Caller::Human,
        };
        assert!(matches!(daemon.handle(get, 2, [8; 16]), Response::Ok(item) if item["title"] == "GitHub"));
    }
}
