use std::collections::BTreeMap;
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

use vault_core::crypto::{Context, RecordKind, SymmetricKey, open, seal};
use vault_core::grants::grant::Grant;
use vault_core::model::Secret;
use zeroize::Zeroizing;

use crate::rng::OsRng;

const CONTEXT: Context<'static> = Context {
    vault: "local",
    record: "grant-cache",
    kind: RecordKind::GrantCache,
};

// grant 받은 값만 앱이 넘긴 grant 키로 암호화해 둔다. Vault 전체가 잠겨도 에이전트가 grant 안의 값은 쓰게 하려는 것이다.
// 키는 앱이 Secure Enclave로 감싸 키체인에 두고 데몬이 뜰 때마다 넘긴다. 데몬은 키를 파일에 쓰지 않는다.
#[derive(Default)]
pub(crate) struct GrantCache {
    key: Option<SymmetricKey>,
    file: Option<PathBuf>,
    entries: BTreeMap<Slot, Secret>,
}

impl std::fmt::Debug for GrantCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GrantCache")
            .field("key", &self.key.is_some())
            .field("entries", &self.entries.len())
            .finish_non_exhaustive()
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub(crate) struct Slot {
    pub project: String,
    pub name: String,
    pub source: String,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Stored {
    #[serde(flatten)]
    slot: Slot,
    value: Zeroizing<String>,
}

impl GrantCache {
    pub(crate) fn set_file(&mut self, file: PathBuf) {
        self.file = Some(file);
    }

    pub(crate) fn has_key(&self) -> bool {
        self.key.is_some()
    }

    // 새 키를 받으면 그 키로 열리는 파일만 믿는다. 열리지 않으면 키가 바뀐 것이라 캐시를 버리고 새로 채운다.
    pub(crate) fn set_key(&mut self, key: SymmetricKey) {
        self.entries.clear();
        if let Some(bytes) = self.file.as_ref().and_then(|f| std::fs::read(f).ok())
            && let Ok(plain) = open(&key, &CONTEXT, &bytes)
            && let Ok(stored) = serde_json::from_slice::<Vec<Stored>>(&plain)
        {
            self.entries = stored
                .into_iter()
                .map(|s| (s.slot, Secret::new(s.value.as_str())))
                .collect();
        }
        self.key = Some(key);
    }

    pub(crate) fn get(&self, slot: &Slot) -> Option<&Secret> {
        self.key.as_ref()?;
        self.entries.get(slot)
    }

    pub(crate) fn put(&mut self, values: impl IntoIterator<Item = (Slot, Secret)>) -> io::Result<()> {
        if self.key.is_none() {
            return Ok(());
        }
        let mut changed = false;
        for (slot, value) in values {
            if self.entries.get(&slot).map(Secret::expose) != Some(value.expose()) {
                self.entries.insert(slot, value);
                changed = true;
            }
        }
        if changed { self.save() } else { Ok(()) }
    }

    pub(crate) fn slots(&self) -> Vec<Slot> {
        self.entries.keys().cloned().collect()
    }

    pub(crate) fn remove(&mut self, slot: &Slot) -> io::Result<()> {
        if self.entries.remove(slot).is_some() {
            self.save()?;
        }
        Ok(())
    }

    // 철회했거나 기간이 끝난 grant의 값은 바로 지운다.
    pub(crate) fn prune(&mut self, grants: &[Grant], now_ms: u64) -> io::Result<()> {
        let before = self.entries.len();
        self.entries.retain(|slot, _| {
            grants.iter().any(|g| {
                !g.once && g.is_active(now_ms) && g.project == slot.project && g.secrets.contains(&slot.name)
            })
        });
        if self.entries.len() == before {
            Ok(())
        } else {
            self.save()
        }
    }

    fn save(&self) -> io::Result<()> {
        let (Some(key), Some(file)) = (&self.key, &self.file) else {
            return Ok(());
        };
        let stored: Vec<Stored> = self
            .entries
            .iter()
            .map(|(slot, value)| Stored {
                slot: slot.clone(),
                value: Zeroizing::new(value.expose().to_owned()),
            })
            .collect();
        let plain = Zeroizing::new(serde_json::to_vec(&stored).map_err(io::Error::other)?);
        let sealed = seal(key, &CONTEXT, &plain, &mut OsRng).map_err(|e| io::Error::other(e.to_string()))?;
        let tmp = file.with_extension("bin.tmp");
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        io::Write::write_all(&mut out, &sealed)?;
        std::fs::rename(tmp, file)
    }
}

#[cfg(test)]
mod tests {
    use vault_core::grants::grant::Grant;
    use vault_core::model::Secret;
    use vault_core::registry::AgentPolicy;

    use super::{GrantCache, Slot};
    use vault_core::crypto::SymmetricKey;

    fn slot(name: &str) -> Slot {
        Slot {
            project: "/p".into(),
            name: name.into(),
            source: format!("vault://personal/{name}/password"),
        }
    }

    fn grant(secrets: &[&str]) -> Grant {
        Grant {
            id: "g".into(),
            project: "/p".into(),
            agent: "claude-code".into(),
            secrets: secrets.iter().map(|s| (*s).to_owned()).collect(),
            modes: vec![AgentPolicy::Exec],
            commands: Vec::new(),
            created_ms: 0,
            expires_ms: None,
            once: false,
        }
    }

    #[test]
    fn reopens_from_disk_with_the_same_key_only() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("vault-grant-cache-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let file = dir.join("grant-cache.bin");
        let mut cache = GrantCache::default();
        cache.set_file(file.clone());
        cache.set_key(SymmetricKey::from_slice(&[7; 32])?);
        cache.put([(slot("API_KEY"), Secret::new("fake-value"))])?;
        let raw = std::fs::read(&file)?;
        assert!(!raw.windows(10).any(|w| w == b"fake-value"));

        let mut again = GrantCache::default();
        again.set_file(file.clone());
        again.set_key(SymmetricKey::from_slice(&[7; 32])?);
        assert_eq!(
            again.get(&slot("API_KEY")).map(Secret::expose),
            Some("fake-value")
        );

        let mut other = GrantCache::default();
        other.set_file(file);
        other.set_key(SymmetricKey::from_slice(&[8; 32])?);
        assert!(other.get(&slot("API_KEY")).is_none());
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn drops_values_no_grant_covers() -> Result<(), Box<dyn std::error::Error>> {
        let mut cache = GrantCache::default();
        cache.set_key(SymmetricKey::from_slice(&[7; 32])?);
        cache.put([(slot("A"), Secret::new("1")), (slot("B"), Secret::new("2"))])?;
        cache.prune(&[grant(&["A"])], 0)?;
        assert!(cache.get(&slot("A")).is_some());
        assert!(cache.get(&slot("B")).is_none());
        Ok(())
    }
}
