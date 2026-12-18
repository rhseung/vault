use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use vault_core::wire::{self, Request, Response};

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
