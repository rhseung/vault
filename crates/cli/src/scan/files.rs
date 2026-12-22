use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use vault_core::env::dotenv;
use vault_core::ssh::key::{self, KeyError};
use zeroize::Zeroizing;

use crate::agent::is_secret_file;
use crate::refs::Failure;

pub enum Text {
    Content(Zeroizing<String>),
    SecretFile,
}

const MAX_BYTES: usize = 1 << 20;

const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    ".venv",
    "venv",
    "__pycache__",
    "dist",
    "build",
    ".next",
    ".turbo",
    ".output",
    "vendor",
    "Pods",
    "DerivedData",
];

const SKIP_FILES: &[&str] = &[
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "Cargo.lock",
    "bun.lockb",
    "Gemfile.lock",
    "poetry.lock",
    "go.sum",
    "composer.lock",
];

fn skipped_file(name: &str) -> bool {
    SKIP_FILES.contains(&name)
        || [".min.js", ".map", ".svg", ".lock"]
            .iter()
            .any(|e| name.ends_with(e))
}

fn read(bytes: Vec<u8>) -> Option<Zeroizing<String>> {
    let bytes = Zeroizing::new(bytes);
    if bytes.len() > MAX_BYTES || bytes.iter().take(8000).any(|&b| b == 0) {
        return None;
    }
    std::str::from_utf8(&bytes)
        .ok()
        .map(|s| Zeroizing::new(s.to_owned()))
}

fn classify(path: &str, bytes: impl FnOnce() -> Option<Vec<u8>>) -> Option<Text> {
    let name = path.rsplit('/').next().unwrap_or(path);
    if is_secret_file(path) {
        return Some(Text::SecretFile);
    }
    if skipped_file(name) {
        return None;
    }
    read(bytes()?).map(Text::Content)
}

fn git(cwd: &Path, args: &[&str]) -> Option<Vec<u8>> {
    Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| o.stdout)
}

pub fn git_dir(cwd: &Path) -> Option<PathBuf> {
    let out = git(cwd, &["rev-parse", "--absolute-git-dir"])?;
    Some(PathBuf::from(String::from_utf8(out).ok()?.trim()))
}

fn names(out: &[u8]) -> Vec<String> {
    out.split(|&b| b == 0)
        .filter(|n| !n.is_empty())
        .map(|n| String::from_utf8_lossy(n).into_owned())
        .collect()
}

// 커밋될 내용은 작업 폴더가 아니라 인덱스에 있다.
pub fn staged_texts(cwd: &Path) -> Result<Vec<(String, Text)>, Failure> {
    let list = git(
        cwd,
        &["diff", "--cached", "--name-only", "--diff-filter=ACMR", "-z"],
    )
    .ok_or_else(|| Failure::Usage("not inside a Git repository".into()))?;
    let root = git(cwd, &["rev-parse", "--show-toplevel"])
        .and_then(|o| String::from_utf8(o).ok())
        .map_or_else(|| cwd.to_path_buf(), |s| PathBuf::from(s.trim()));
    Ok(names(&list)
        .into_iter()
        .filter_map(|path| {
            let text = classify(&path, || git(&root, &["show", &format!(":{path}")]))?;
            Some((path, text))
        })
        .collect())
}

pub fn texts(roots: &[PathBuf], cwd: &Path) -> Vec<(String, Text)> {
    let mut out = Vec::new();
    for root in roots {
        let files = if root.is_file() {
            vec![root.clone()]
        } else if let Some(list) = git(
            root,
            &["ls-files", "-z", "--cached", "--others", "--exclude-standard"],
        ) {
            names(&list).into_iter().map(|n| root.join(n)).collect()
        } else {
            let mut found = Vec::new();
            walk(root, 0, 32, &mut found, &|_| true);
            found
        };
        for file in files {
            let shown = file.strip_prefix(cwd).unwrap_or(&file).display().to_string();
            if let Some(text) = classify(&shown, || fs::read(&file).ok()) {
                out.push((shown, text));
            }
        }
    }
    out
}

fn walk(dir: &Path, depth: usize, max: usize, out: &mut Vec<PathBuf>, keep: &dyn Fn(&Path) -> bool) {
    if depth > max {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        if kind.is_dir() {
            if !SKIP_DIRS.contains(&name.as_str()) && keep(&path) {
                walk(&path, depth + 1, max, out, keep);
            }
        } else if kind.is_file() {
            out.push(path);
        }
    }
}

const HOME_SKIP: &[&str] = &[
    "Library",
    ".Trash",
    ".cache",
    ".cargo",
    ".rustup",
    ".npm",
    ".pnpm-store",
    ".bun",
    "Applications",
    "Pictures",
    "Music",
    "Movies",
    ".local",
    "go",
    ".gradle",
    ".m2",
    ".docker",
    ".vscode",
    ".cursor",
    ".orbstack",
];

fn dotenv_file(name: &str) -> bool {
    (name == ".env" || name.starts_with(".env."))
        && ![".example", ".sample", ".template", ".dist"]
            .iter()
            .any(|e| name.ends_with(e))
}

pub fn home(home: &Path) -> Vec<Value> {
    let mut files = Vec::new();
    walk(home, 0, 6, &mut files, &|path| {
        path.parent() != Some(home)
            || path
                .file_name()
                .is_some_and(|n| !HOME_SKIP.contains(&n.to_string_lossy().as_ref()))
    });
    let mut out: Vec<Value> = files
        .iter()
        .filter(|f| f.file_name().is_some_and(|n| dotenv_file(&n.to_string_lossy())))
        .filter_map(|f| dotenv_found(f))
        .collect();
    out.extend(ssh_keys(&home.join(".ssh")));
    out
}

fn dotenv_found(file: &Path) -> Option<Value> {
    let text = Zeroizing::new(fs::read_to_string(file).ok()?);
    let secrets = dotenv::parse(&text)
        .ok()?
        .iter()
        .filter(|p| !p.value.is_empty() && !p.value.starts_with("vault://") && !dotenv::is_public(&p.name))
        .count();
    let name = file.file_name()?.to_string_lossy().into_owned();
    let dir = file.parent()?.display().to_string();
    (secrets > 0).then(|| {
        json!({
            "kind": "dotenv",
            "path": file,
            "secrets": secrets,
            "next": format!("cd {} && vault env import {name}", shell_quote(&dir)),
        })
    })
}

// 암호가 걸린 키는 평문이 아니므로 알리지 않는다.
fn ssh_keys(dir: &Path) -> Vec<Value> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for path in entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file())
    {
        let Ok(text) = fs::read_to_string(&path).map(Zeroizing::new) else {
            continue;
        };
        if !text.trim_start().starts_with("-----BEGIN") || !text.contains("PRIVATE KEY") {
            continue;
        }
        let shown = shell_quote(&path.display().to_string());
        match key::describe(&text) {
            Ok(described) => out.push(json!({
                "kind": "ssh-key",
                "path": path,
                "fingerprint": described.fingerprint,
                "next": format!("vault ssh import {shown}"),
            })),
            Err(KeyError::Encrypted) => {}
            Err(_) if text.contains("ENCRYPTED") => {}
            Err(_) => out.push(json!({
                "kind": "ssh-key",
                "path": path,
                "next": format!("ssh-keygen -p -o -f {shown}, then vault ssh import {shown}"),
            })),
        }
    }
    out
}

fn shell_quote(text: &str) -> String {
    if text
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "/._-~".contains(c))
    {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

pub fn make_executable(file: &Path) -> io::Result<()> {
    let mut permissions = fs::metadata(file)?.permissions();
    permissions.set_mode(permissions.mode() | 0o111);
    fs::set_permissions(file, permissions)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{dotenv_file, home};

    #[test]
    fn dotenv_names() {
        assert!(dotenv_file(".env"));
        assert!(dotenv_file(".env.local"));
        assert!(!dotenv_file(".env.example"));
        assert!(!dotenv_file("env.ts"));
    }

    #[test]
    fn home_scan_finds_dotenv_files_with_values() -> std::io::Result<()> {
        let dir = std::env::temp_dir().join(format!("vault-scan-{}", std::process::id()));
        let project = dir.join("code/app");
        fs::create_dir_all(&project)?;
        fs::create_dir_all(dir.join("Library/app"))?;
        fs::write(
            project.join(".env"),
            "API_TOKEN=fake-value\nNEXT_PUBLIC_URL=http://x\n",
        )?;
        fs::write(project.join(".env.example"), "API_TOKEN=\n")?;
        fs::write(dir.join("code/.env"), "TOKEN=vault://dev/a/b\n")?;
        fs::write(dir.join("Library/app/.env"), "TOKEN=fake\n")?;
        let found = home(&dir);
        fs::remove_dir_all(&dir)?;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0]["secrets"], 1);
        assert!(
            found[0]["next"]
                .as_str()
                .is_some_and(|n| n.ends_with("vault env import .env"))
        );
        Ok(())
    }
}
