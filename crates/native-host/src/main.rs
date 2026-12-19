mod frame;

use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::ExitCode;

use serde_json::Value;
use vault_core::wire::browser::{Route, error, route};
use vault_core::wire::{self, Request};

struct Daemon {
    socket: Option<PathBuf>,
    stream: Option<(UnixStream, BufReader<UnixStream>)>,
}

impl Daemon {
    // 앱이 나중에 켜질 수 있어 요청마다 연결을 확인하고, 끊기면 다음 요청에서 다시 붙는다.
    fn call(&mut self, request: &Request) -> Value {
        for _ in 0..2 {
            if self.stream.is_none() {
                self.stream = self.connect();
            }
            let Some((writer, reader)) = self.stream.as_mut() else {
                return error("app-off", "Vault is not running");
            };
            let mut line = String::new();
            let sent = serde_json::to_writer(&mut *writer, request)
                .map_err(io::Error::other)
                .and_then(|()| writer.write_all(b"\n"))
                .and_then(|()| reader.read_line(&mut line));
            match sent {
                Ok(n) if n > 0 => {
                    return serde_json::from_str(line.trim_end())
                        .unwrap_or_else(|_| error("internal", "unreadable reply from Vault"));
                }
                _ => self.stream = None,
            }
        }
        error("app-off", "Vault is not running")
    }

    fn connect(&self) -> Option<(UnixStream, BufReader<UnixStream>)> {
        let stream = UnixStream::connect(self.socket.as_ref()?).ok()?;
        let reader = BufReader::new(stream.try_clone().ok()?);
        Some((stream, reader))
    }
}

fn main() -> ExitCode {
    match relay() {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

fn relay() -> io::Result<()> {
    let socket = std::env::var_os("VAULT_SOCKET")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| wire::default_socket(&PathBuf::from(home))));
    let mut daemon = Daemon { socket, stream: None };
    let (mut stdin, mut stdout) = (io::stdin().lock(), io::stdout().lock());
    while let Some(message) = frame::read(&mut stdin)? {
        let reply = match serde_json::from_slice::<Value>(&message) {
            Ok(message) => match route(&message) {
                Route::Reply(reply) => reply,
                Route::Daemon(request) => daemon.call(&request),
            },
            Err(_) => error("input", "message is not JSON"),
        };
        let body = serde_json::to_vec(&reply)?;
        if body.len() > frame::MAX_OUTGOING {
            frame::write(
                &mut stdout,
                &serde_json::to_vec(&error("internal", "reply too large"))?,
            )?;
        } else {
            frame::write(&mut stdout, &body)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use vault_core::registry::Caller;

    use super::Daemon;

    #[test]
    fn says_app_off_when_nothing_listens() {
        let mut daemon = Daemon {
            socket: Some(std::env::temp_dir().join("vault-native-host-test-missing.sock")),
            stream: None,
        };
        let reply = daemon.call(&vault_core::wire::Request {
            op: "daemon.status".into(),
            input: json!({}),
            caller: Caller::Human,
        });
        assert_eq!(reply["error"]["code"], "app-off");
    }
}
