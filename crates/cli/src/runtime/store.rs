use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use nix::sys::signal::{Signal, kill};
use nix::unistd::Pid;
use serde::{Deserialize, Serialize};
use vault_core::env::manifest::Manifest;
use vault_core::model::Secret;

use super::{Lease, Minted, RuntimeError, hex, now_ms};

// 장부에는 값이 없다. 어느 실행이 어떤 lease를 들고 있는지와 만료만 적어 `vault lease revoke`가 그 실행을 끝내게 한다.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    pub lease: String,
    pub env: Vec<String>,
    pub project: String,
    pub command: String,
    pub owner: u32,
    pub child: Option<u32>,
    pub created_ms: u64,
    pub expires_ms: Option<u64>,
}

fn dir() -> Option<PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .map(|dir| dir.join("vault/leases"))
}

fn alive(pid: u32) -> bool {
    i32::try_from(pid).is_ok_and(|pid| kill(Pid::from_raw(pid), None).is_ok())
}

fn write(record: &Record) -> std::io::Result<()> {
    let Some(dir) = dir() else {
        return Ok(());
    };
    fs::create_dir_all(&dir)?;
    let text = serde_json::to_string_pretty(record).map_err(std::io::Error::other)?;
    let mut file = fs::File::create(dir.join(format!("{}.json", record.id)))?;
    file.write_all(text.as_bytes())
}

fn remove(id: &str) {
    if let Some(dir) = dir() {
        let _ = fs::remove_file(dir.join(format!("{id}.json")));
    }
}

// 주인 프로세스가 죽은 기록은 지운다. 그 토큰은 만료까지 남지만 이 기기에서는 더 쓰지 않는다.
pub fn list() -> Vec<Record> {
    let Some(dir) = dir() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<Record> = entries
        .flatten()
        .filter_map(|entry| fs::read_to_string(entry.path()).ok())
        .filter_map(|text| serde_json::from_str::<Record>(&text).ok())
        .filter(|record| {
            let keep = alive(record.owner);
            if !keep {
                remove(&record.id);
            }
            keep
        })
        .collect();
    out.sort_by_key(|r| r.created_ms);
    out
}

pub enum Revoked {
    Stopped(Record),
    Missing,
}

// 값을 장부에 두지 않으므로 회수는 그 실행이 한다. 자식 명령을 끝내면 실행이 lease를 회수하고 기록을 지운다.
pub fn revoke(id: &str) -> Revoked {
    let Some(record) = list().into_iter().find(|r| r.id == id || r.id.starts_with(id)) else {
        return Revoked::Missing;
    };
    let target = record.child.unwrap_or(record.owner);
    if let Ok(pid) = i32::try_from(target) {
        let _ = kill(Pid::from_raw(pid), Signal::SIGTERM);
    }
    Revoked::Stopped(record)
}

struct Active {
    record: Record,
    since: u64,
    lease: Box<dyn Lease + Send>,
    minted: Minted,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session").finish_non_exhaustive()
    }
}

#[derive(Default)]
pub struct Session {
    active: Arc<Mutex<Vec<Active>>>,
    stop: Arc<AtomicBool>,
    renewer: Option<thread::JoinHandle<()>>,
}

#[derive(Debug, Clone)]
pub struct Want {
    pub env: String,
    pub provider: Option<(String, String)>,
    pub lease: Option<String>,
}

fn new_id() -> String {
    let mut bytes = [0_u8; 6];
    let _ = getrandom::fill(&mut bytes);
    hex(&bytes)
}

impl Session {
    pub fn is_empty(&self) -> bool {
        self.active
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
    }

    // provider는 provider마다 한 번에 묻고, lease는 이름마다 한 번 발급해 같은 lease를 쓰는 변수끼리 나눈다.
    pub fn open(
        root: &Path,
        manifest: &Manifest,
        wants: &[Want],
        filled: &BTreeMap<String, Secret>,
        command: &str,
    ) -> Result<(BTreeMap<String, Secret>, Self), RuntimeError> {
        let mut values = BTreeMap::new();
        let mut by_provider: BTreeMap<&str, Vec<(&str, &str)>> = BTreeMap::new();
        let mut by_lease: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for want in wants {
            if let Some((provider, key)) = &want.provider {
                by_provider.entry(provider).or_default().push((&want.env, key));
            }
            if let Some(lease) = &want.lease {
                by_lease.entry(lease).or_default().push(&want.env);
            }
        }
        for (name, entries) in by_provider {
            let provider = super::provider(root, manifest, name, filled)?;
            let keys: Vec<&str> = entries.iter().map(|(_, key)| *key).collect();
            let mut got = provider.get_batch(&keys)?;
            for (env, key) in entries {
                let value = got
                    .get(key)
                    .map(|v| Secret::new(v.expose()))
                    .ok_or_else(|| super::plugin_error(format!("provider `{name}` has no `{key}`")))?;
                values.insert(env.to_owned(), value);
            }
            got.clear();
        }
        let session = Self::default();
        let project = root.display().to_string();
        for (name, envs) in by_lease {
            let lease = super::lease(root, manifest, name, filled)?;
            let minted = match lease.mint() {
                Ok(minted) => minted,
                Err(error) => {
                    session.close();
                    return Err(error);
                }
            };
            for env in &envs {
                values.insert((*env).to_owned(), Secret::new(minted.value.expose()));
            }
            let record = Record {
                id: minted
                    .id
                    .clone()
                    .filter(|id| !id.is_empty())
                    .unwrap_or_else(new_id),
                lease: name.to_owned(),
                env: envs.iter().map(|e| (*e).to_owned()).collect(),
                project: project.clone(),
                command: command.to_owned(),
                owner: std::process::id(),
                child: None,
                created_ms: now_ms(),
                expires_ms: minted.expires_ms,
            };
            let _ = write(&record);
            session
                .active
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(Active {
                    since: record.created_ms,
                    record,
                    lease,
                    minted,
                });
        }
        Ok((values, session))
    }

    pub fn started(&mut self, child: u32) {
        let mut active = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        if active.is_empty() {
            return;
        }
        for entry in active.iter_mut() {
            entry.record.child = Some(child);
            let _ = write(&entry.record);
        }
        drop(active);
        let active = Arc::clone(&self.active);
        let stop = Arc::clone(&self.stop);
        self.renewer = Some(thread::spawn(move || renew_loop(&active, &stop)));
    }

    pub fn close(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(renewer) = self.renewer.take() {
            let _ = renewer.join();
        }
        let active = std::mem::take(&mut *self.active.lock().unwrap_or_else(PoisonError::into_inner));
        for entry in active {
            if let Err(error) = entry.lease.revoke(&entry.minted) {
                let _ = writeln!(
                    std::io::stderr(),
                    "vault: could not revoke lease {}: {error}",
                    entry.record.lease
                );
            }
            remove(&entry.record.id);
        }
    }
}

// 남은 시간이 처음의 5분의 1 밑으로 내려가면 늘린다. 늘릴 수 없는 lease는 만료까지 둔다.
fn renew_loop(active: &Mutex<Vec<Active>>, stop: &AtomicBool) {
    while !stop.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_millis(500));
        let now = now_ms();
        let mut active = active.lock().unwrap_or_else(PoisonError::into_inner);
        for entry in active.iter_mut() {
            let Some(expires) = entry.minted.expires_ms else {
                continue;
            };
            let total = expires.saturating_sub(entry.since).max(1);
            if expires.saturating_sub(now) * 5 > total {
                continue;
            }
            match entry.lease.renew(&entry.minted) {
                Ok(Some(next)) if next > expires => {
                    entry.minted.expires_ms = Some(next);
                    entry.since = now;
                    entry.record.expires_ms = Some(next);
                    let _ = write(&entry.record);
                }
                _ => entry.minted.expires_ms = None,
            }
        }
    }
}
