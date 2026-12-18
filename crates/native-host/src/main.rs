mod frame;

use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::ExitCode;

use serde_json::Value;
use vault_core::registry::Caller;
use vault_core::wire::{self, Request};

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
    let socket = socket.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no socket path"))?;
    let stream = UnixStream::connect(socket)?;
    let mut daemon_in = stream.try_clone()?;
    let mut daemon_out = BufReader::new(stream);
    let (mut stdin, mut stdout) = (io::stdin().lock(), io::stdout().lock());
    while let Some(message) = frame::read(&mut stdin)? {
        let message: Value = serde_json::from_slice(&message)?;
        // 호출자는 확장이 정하지 않는다. 확장을 거친 요청은 사람의 요청으로만 보낸다.
        let request = Request {
            op: message
                .get("op")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            input: message.get("input").cloned().unwrap_or(Value::Null),
            caller: Caller::Human,
        };
        serde_json::to_writer(&mut daemon_in, &request)?;
        daemon_in.write_all(b"\n")?;
        let mut line = String::new();
        daemon_out.read_line(&mut line)?;
        frame::write(&mut stdout, line.trim_end().as_bytes())?;
    }
    Ok(())
}
