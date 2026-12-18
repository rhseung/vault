use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use vault_core::env::shell::AGENT_VARS;
use vault_core::registry::Caller;
use vault_core::wire::{self, Request, Response};

// 에이전트가 띄운 셸에서 부르면 에이전트로 알린다. 데몬의 호출자 확인(코드 서명, 부모 프로세스)이 붙기 전까지의 1차 구분이다.
pub fn caller() -> Caller {
    AGENT_VARS
        .iter()
        .find(|(var, _)| std::env::var_os(var).is_some())
        .map_or(Caller::Human, |(_, name)| Caller::Agent {
            name: (*name).to_owned(),
        })
}

pub trait Transport {
    fn send(&mut self, request: &Request) -> io::Result<Response>;
}

#[derive(Debug)]
pub struct Socket {
    path: PathBuf,
}

impl Socket {
    pub fn from_env() -> io::Result<Self> {
        let path = std::env::var_os("VAULT_SOCKET")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| wire::default_socket(Path::new(&home))));
        path.map(|path| Self { path })
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "set VAULT_SOCKET or HOME"))
    }

    pub fn ping(&self) -> io::Result<()> {
        UnixStream::connect(&self.path).map(drop)
    }
}

impl Transport for Socket {
    fn send(&mut self, request: &Request) -> io::Result<Response> {
        let mut stream = UnixStream::connect(&self.path)?;
        serde_json::to_writer(&mut stream, request)?;
        stream.write_all(b"\n")?;
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line)?;
        Ok(serde_json::from_str(&line)?)
    }
}
