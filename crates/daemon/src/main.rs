use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use vault_core::wire;
use vault_daemon::Daemon;

fn main() -> ExitCode {
    let socket = std::env::var_os("VAULT_SOCKET")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| wire::default_socket(&PathBuf::from(home))));
    let Some(socket) = socket else {
        let _ = writeln!(io::stderr(), "vaultd: set VAULT_SOCKET or HOME");
        return ExitCode::FAILURE;
    };
    match Daemon::new("local").serve(&socket) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr(), "vaultd: {error}");
            ExitCode::FAILURE
        }
    }
}
