use std::collections::BTreeMap;
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use vault_core::env::manifest::{self, Entry, Manifest, Source};
use vault_core::items::health;
use vault_core::model::State;
use vault_core::refs::read::find_item;
use vault_core::registry::Address;

// 앱은 샌드박스 안에 있어 프로젝트 폴더를 직접 읽지 못한다. 데몬이 CLI·에이전트가 쓴 프로젝트 경로를 기억해 두고 대신 읽는다.
#[derive(Debug, Default)]
pub(crate) struct Projects {
    file: Option<PathBuf>,
    seen: BTreeMap<String, u64>,
}

impl Projects {
    pub fn open(&mut self, file: PathBuf) -> io::Result<()> {
        match std::fs::read(&file) {
            Ok(bytes) => self.seen = serde_json::from_slice(&bytes).map_err(io::Error::other)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        self.file = Some(file);
        Ok(())
    }

    pub fn note(&mut self, input: &Value, now_ms: u64) {
        let Some(root) = input.get("project").and_then(Value::as_str) else {
            return;
        };
        if !Path::new(root).is_absolute() || !Path::new(root).join(manifest::FILE).is_file() {
            return;
        }
        let known = self.seen.contains_key(root);
        self.seen.insert(root.to_owned(), now_ms);
        // 쓰임마다 디스크에 쓰지 않는다. 처음 본 프로젝트만 바로 남기고 시각은 다른 변경 때 같이 남는다.
        if !known {
            let _ = self.save();
        }
    }

    pub fn add(&mut self, path: &str, now_ms: u64) -> Result<(), &'static str> {
        let root = Path::new(path);
        if !root.is_absolute() {
            return Err("give an absolute path");
        }
        if !root.join(manifest::FILE).is_file() {
            return Err("this folder has no vault.toml");
        }
        self.seen.insert(path.to_owned(), now_ms);
        self.save().map_err(|_| "could not save the project list")
    }

    pub fn forget(&mut self, path: &str) -> bool {
        let removed = self.seen.remove(path).is_some();
        if removed {
            let _ = self.save();
        }
        removed
    }

    pub fn list(&self, state: Option<&State>, now_ms: u64) -> Vec<Value> {
        let mut roots: Vec<(&String, &u64)> = self.seen.iter().collect();
        roots.sort_by_key(|(_, last)| std::cmp::Reverse(**last));
        roots
            .into_iter()
            .map(|(root, last)| describe(Path::new(root), *last, state, now_ms))
            .collect()
    }

    fn save(&self) -> io::Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let tmp = file.with_extension("json.tmp");
        let out = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        serde_json::to_writer(out, &self.seen).map_err(io::Error::other)?;
        std::fs::rename(tmp, file)
    }
}

fn describe(root: &Path, last_ms: u64, state: Option<&State>, now_ms: u64) -> Value {
    let folder = root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_owned();
    let mut out = json!({ "path": root.to_string_lossy(), "name": folder, "last_ms": last_ms });
    let manifest = match load(root) {
        Ok(manifest) => manifest,
        Err(message) => {
            out["error"] = json!(message);
            return out;
        }
    };
    if !manifest.project.name.is_empty() {
        out["name"] = json!(manifest.project.name);
    }
    let profiles: Vec<&String> = manifest.profiles.keys().collect();
    let keys: Vec<Value> = manifest
        .env
        .keys()
        .chain(manifest.profiles.values().flat_map(|p| p.env.keys()))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .map(|name| key(&manifest, name, state, now_ms))
        .collect();
    out["profiles"] = json!(profiles);
    out["keys"] = json!(keys);
    out
}

fn load(root: &Path) -> Result<Manifest, String> {
    let read = |name: &str| std::fs::read_to_string(root.join(name));
    let base = read(manifest::FILE).map_err(|_| "vault.toml is gone".to_owned())?;
    let mut manifest = Manifest::parse(&base).map_err(|e| e.to_string())?;
    if let Ok(local) = read(manifest::LOCAL_FILE) {
        manifest = manifest.overlay(Manifest::parse(&local).map_err(|e| format!("vault.local.toml: {e}"))?);
    }
    Ok(manifest)
}

fn key(manifest: &Manifest, name: &str, state: Option<&State>, now_ms: u64) -> Value {
    let base = manifest.env.get(name);
    let overrides: Map<String, Value> = manifest
        .profiles
        .iter()
        .filter_map(|(profile, p)| {
            p.env
                .get(name)
                .map(|e| (profile.clone(), source(e, state, now_ms)))
        })
        .collect();
    let first = base.or_else(|| manifest.profiles.values().find_map(|p| p.env.get(name)));
    let mut out = json!({
        "name": name,
        "base": base.map(|e| source(e, state, now_ms)),
        "profiles": overrides,
    });
    if let Some(entry) = first {
        out["secret"] = json!(entry.is_secret());
        out["agent"] = json!(entry.agent);
        if let Some(description) = &entry.description {
            out["description"] = json!(description);
        }
    }
    out
}

// 값은 돌려주지 않는다. ref는 주소와 가리키는 항목, sealed·value는 종류만.
fn source(entry: &Entry, state: Option<&State>, now_ms: u64) -> Value {
    match entry.source() {
        Source::Reference(reference) => {
            let mut out = json!({ "kind": "ref", "ref": reference });
            if let Some(state) = state
                && let Ok(address) = Address::parse(reference)
                && address.vault.eq_ignore_ascii_case(state.vault())
            {
                match find_item(state, &address.item) {
                    Ok(Some(item)) => {
                        out["item"] = json!({ "id": item.id.0, "title": item.title, "type": item.item_type, "color": item.color });
                        if let Some(day) = health::expires(item) {
                            out["expires_in_days"] = json!(day - health::days(now_ms));
                        }
                    }
                    Ok(None) => out["unresolved"] = json!(true),
                    Err(_) => out["ambiguous"] = json!(true),
                }
            }
            out
        }
        Source::Sealed(_) => json!({ "kind": "sealed", "from": entry.from }),
        Source::Value(_) => json!({ "kind": "value" }),
        Source::Provider { provider, key } => json!({ "kind": "provider", "provider": provider, "key": key }),
        Source::Lease(lease) => json!({ "kind": "lease", "lease": lease }),
        Source::Missing => json!({ "kind": "missing" }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_keys_and_profiles_without_values() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!("vault-projects-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            dir.join(manifest::FILE),
            "[project]\nname = \"shop\"\n\n[env]\nPORT = { value = \"3000\" }\nAPI_KEY = { ref = \"vault://Personal/Stripe/key\" }\n\n[profiles.prod.env]\nAPI_KEY = { ref = \"vault://Personal/Stripe Live/key\" }\n",
        )?;
        let mut projects = Projects::default();
        projects.note(&json!({ "project": dir.to_string_lossy() }), 5);
        projects.note(&json!({ "project": "relative" }), 6);
        let list = projects.list(None, 0);
        assert_eq!(list.len(), 1);
        let shop = &list[0];
        assert_eq!(shop["name"], "shop");
        assert_eq!(shop["profiles"], json!(["prod"]));
        assert_eq!(shop["keys"][0]["name"], "API_KEY");
        assert_eq!(
            shop["keys"][0]["profiles"]["prod"]["ref"],
            "vault://Personal/Stripe Live/key"
        );
        assert_eq!(shop["keys"][1]["base"], json!({ "kind": "value" }));
        assert!(!shop.to_string().contains("3000"));
        std::fs::remove_dir_all(dir)
    }
}
