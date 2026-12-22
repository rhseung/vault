use std::collections::BTreeMap;

use serde_json::{Value, json};
use vault_core::model::Secret;
use zeroize::Zeroizing;

use super::{Lease, LuaPlugin, Minted, Provider, RuntimeError, exec, now_ms, plugin_error};

fn text(value: &Value, what: &str) -> Result<Secret, RuntimeError> {
    value
        .as_str()
        .map(Secret::new)
        .ok_or_else(|| plugin_error(format!("{what} did not return a string")))
}

fn argv(config: &Value, name: &str, key: &str) -> Result<Option<Vec<String>>, RuntimeError> {
    let Some(list) = config.get(key) else {
        return Ok(None);
    };
    list.as_array()
        .and_then(|items| {
            items
                .iter()
                .map(|v| v.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()
        })
        .filter(|items| !items.is_empty())
        .map(Some)
        .ok_or_else(|| plugin_error(format!("`{name}`: {key} must be a list of strings")))
}

fn run(name: &str, argv: &[String], stdin: Option<&str>) -> Result<Zeroizing<String>, RuntimeError> {
    let output = exec(argv, stdin)?;
    if !output.status.success() {
        // stderr는 값이 섞일 수 있어 옮기지 않는다.
        return Err(plugin_error(format!(
            "`{name}`: {} exited with {}",
            argv[0],
            output.status.code().unwrap_or(-1)
        )));
    }
    let out = Zeroizing::new(String::from_utf8_lossy(&output.stdout).into_owned());
    Ok(Zeroizing::new(out.trim_end_matches(['\n', '\r']).to_owned()))
}

pub struct CommandProvider {
    name: String,
    get: Vec<String>,
    put: Option<Vec<String>>,
    test: Option<Vec<String>>,
}

impl CommandProvider {
    pub fn new(name: &str, config: &Value) -> Result<Self, RuntimeError> {
        Ok(Self {
            name: name.to_owned(),
            get: argv(config, name, "get")?
                .ok_or_else(|| plugin_error(format!("provider `{name}` needs get")))?,
            put: argv(config, name, "put")?,
            test: argv(config, name, "test")?,
        })
    }
}

fn with_key(argv: &[String], key: &str) -> Vec<String> {
    argv.iter().map(|a| a.replace("{key}", key)).collect()
}

impl Provider for CommandProvider {
    fn get(&self, key: &str) -> Result<Secret, RuntimeError> {
        let out = run(&self.name, &with_key(&self.get, key), None)?;
        Ok(Secret::new(out.as_str()))
    }

    fn put(&self, key: &str, value: &Secret) -> Result<(), RuntimeError> {
        let put = self
            .put
            .as_ref()
            .ok_or_else(|| plugin_error(format!("provider `{}` has no put", self.name)))?;
        run(&self.name, &with_key(put, key), Some(value.expose())).map(drop)
    }

    fn encrypt(&self, _: &Secret) -> Result<Option<String>, RuntimeError> {
        Ok(None)
    }

    fn test(&self) -> Result<(), RuntimeError> {
        match &self.test {
            Some(test) => run(&self.name, test, None).map(drop),
            None => Ok(()),
        }
    }
}

pub struct LuaProvider {
    plugin: LuaPlugin,
    config: Value,
}

impl LuaProvider {
    pub fn new(name: &str, source: &str, config: Value) -> Result<Self, RuntimeError> {
        Ok(Self {
            plugin: LuaPlugin::load(name, source)?,
            config,
        })
    }
}

impl Provider for LuaProvider {
    fn get(&self, key: &str) -> Result<Secret, RuntimeError> {
        text(&self.plugin.call("get", &[&self.config, &json!(key)])?, "get")
    }

    fn get_batch(&self, keys: &[&str]) -> Result<BTreeMap<String, Secret>, RuntimeError> {
        if !self.plugin.has("get_batch") {
            return keys
                .iter()
                .map(|key| self.get(key).map(|value| ((*key).to_owned(), value)))
                .collect();
        }
        let out = self.plugin.call("get_batch", &[&self.config, &json!(keys)])?;
        keys.iter()
            .map(|key| {
                let value = out
                    .get(*key)
                    .ok_or_else(|| plugin_error(format!("get_batch returned nothing for `{key}`")))?;
                text(value, "get_batch").map(|value| ((*key).to_owned(), value))
            })
            .collect()
    }

    fn put(&self, key: &str, value: &Secret) -> Result<(), RuntimeError> {
        self.plugin
            .call("put", &[&self.config, &json!(key), &json!(value.expose())])
            .map(drop)
    }

    fn encrypt(&self, value: &Secret) -> Result<Option<String>, RuntimeError> {
        if !self.plugin.has("encrypt") {
            return Ok(None);
        }
        let out = self
            .plugin
            .call("encrypt", &[&self.config, &json!(value.expose())])?;
        Ok(Some(out.as_str().map(str::to_owned).ok_or_else(|| {
            plugin_error("encrypt did not return a string")
        })?))
    }

    fn test(&self) -> Result<(), RuntimeError> {
        if self.plugin.has("test") {
            self.plugin.call("test", &[&self.config])?;
        }
        Ok(())
    }
}

pub struct CommandLease {
    name: String,
    mint: Vec<String>,
    renew: Option<Vec<String>>,
    revoke: Option<Vec<String>>,
    ttl_ms: Option<u64>,
}

impl CommandLease {
    pub fn new(name: &str, config: &Value) -> Result<Self, RuntimeError> {
        Ok(Self {
            name: name.to_owned(),
            mint: argv(config, name, "mint")?
                .ok_or_else(|| plugin_error(format!("lease `{name}` needs mint")))?,
            renew: argv(config, name, "renew")?,
            revoke: argv(config, name, "revoke")?,
            ttl_ms: config
                .get("ttl")
                .and_then(Value::as_u64)
                .map(|s| s.saturating_mul(1000)),
        })
    }
}

impl Lease for CommandLease {
    fn mint(&self) -> Result<Minted, RuntimeError> {
        let value = run(&self.name, &self.mint, None)?;
        if value.is_empty() {
            return Err(plugin_error(format!(
                "lease `{}`: mint printed nothing",
                self.name
            )));
        }
        Ok(Minted {
            value: Secret::new(value.as_str()),
            id: None,
            expires_ms: self.ttl_ms.map(|ttl| now_ms().saturating_add(ttl)),
            handle: Zeroizing::new(String::new()),
        })
    }

    fn renew(&self, minted: &Minted) -> Result<Option<u64>, RuntimeError> {
        let (Some(renew), Some(ttl)) = (&self.renew, self.ttl_ms) else {
            return Ok(None);
        };
        run(&self.name, renew, Some(minted.value.expose()))?;
        Ok(Some(now_ms().saturating_add(ttl)))
    }

    fn revoke(&self, minted: &Minted) -> Result<(), RuntimeError> {
        match &self.revoke {
            Some(revoke) => run(&self.name, revoke, Some(minted.value.expose())).map(drop),
            None => Ok(()),
        }
    }
}

// 실행 중에 다른 스레드에서 갱신하고 회수하므로 Lua 상태를 들고 있지 않고 부를 때마다 새로 띄운다.
pub struct LuaLease {
    name: String,
    source: String,
    config: Value,
}

impl LuaLease {
    pub fn new(name: &str, source: String, config: Value) -> Result<Self, RuntimeError> {
        let plugin = LuaPlugin::load(name, &source)?;
        if !plugin.has("mint") {
            return Err(RuntimeError::Missing(name.to_owned(), "mint".into()));
        }
        Ok(Self {
            name: name.to_owned(),
            source,
            config,
        })
    }

    fn plugin(&self) -> Result<LuaPlugin, RuntimeError> {
        LuaPlugin::load(&self.name, &self.source)
    }
}

fn expiry(out: &Value) -> Option<u64> {
    out.get("expires_in")
        .and_then(Value::as_u64)
        .map(|s| now_ms().saturating_add(s.saturating_mul(1000)))
}

impl Lease for LuaLease {
    fn mint(&self) -> Result<Minted, RuntimeError> {
        let out = self.plugin()?.call("mint", &[&self.config])?;
        let (value, id, expires_ms) = match &out {
            Value::String(_) => (text(&out, "mint")?, None, None),
            Value::Object(fields) => (
                text(fields.get("value").unwrap_or(&Value::Null), "mint")?,
                fields.get("id").and_then(Value::as_str).map(str::to_owned),
                expiry(&out),
            ),
            _ => {
                return Err(plugin_error(format!(
                    "lease `{}`: mint returned nothing",
                    self.name
                )));
            }
        };
        Ok(Minted {
            value,
            id,
            expires_ms,
            handle: Zeroizing::new(out.to_string()),
        })
    }

    fn renew(&self, minted: &Minted) -> Result<Option<u64>, RuntimeError> {
        let plugin = self.plugin()?;
        if !plugin.has("renew") {
            return Ok(None);
        }
        let lease: Value = serde_json::from_str(&minted.handle).unwrap_or(Value::Null);
        let out = plugin.call("renew", &[&self.config, &lease])?;
        Ok(expiry(&out))
    }

    fn revoke(&self, minted: &Minted) -> Result<(), RuntimeError> {
        let plugin = self.plugin()?;
        if !plugin.has("revoke") {
            return Ok(());
        }
        let lease: Value = serde_json::from_str(&minted.handle).unwrap_or(Value::Null);
        plugin.call("revoke", &[&self.config, &lease]).map(drop)
    }
}
