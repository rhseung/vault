use std::fs;
use std::path::PathBuf;

use toml_edit::DocumentMut;

use crate::refs::Failure;

pub fn path() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|dir| dir.join("vault/config.toml"))
}

pub fn read() -> DocumentMut {
    path()
        .and_then(|file| fs::read_to_string(file).ok())
        .and_then(|text| text.parse().ok())
        .unwrap_or_default()
}

pub fn write(doc: &DocumentMut) -> Result<(), Failure> {
    let file = path().ok_or_else(|| Failure::Usage("set HOME".into()))?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(Failure::Io)?;
    }
    fs::write(file, doc.to_string()).map_err(Failure::Io)
}

pub fn shell_agents() -> Vec<String> {
    read()
        .get("shell")
        .and_then(|s| s.get("agents"))
        .and_then(|a| a.as_array())
        .map_or_default(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
}
