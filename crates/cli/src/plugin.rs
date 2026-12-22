use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use serde::Deserialize;
use serde_json::{Value, json};
use toml_edit::{Item, Table, value};
use vault_core::registry::{self, Address, ShellPluginSpec, Text};

use crate::refs::{self, Extra, ExtraFile, Failure};
use crate::{config, output};

// 내장 플러그인(catalog/plugins)과 ~/.config/vault/plugins/<이름>.toml에 둔 사용자 플러그인을 같은 모양으로 다룬다.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plugin {
    pub id: String,
    pub name: String,
    pub executable: String,
    #[serde(rename = "type")]
    pub item_type: String,
    #[serde(default)]
    pub env: Vec<EnvSlot>,
    #[serde(default)]
    pub file: Vec<FileSlot>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvSlot {
    pub name: String,
    pub field: String,
    pub label: Option<Label>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Label {
    pub ko: String,
    pub en: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileSlot {
    pub env: String,
    pub field: String,
    pub base: Option<String>,
    pub template: String,
}

fn label(text: Option<&Text>) -> Option<Label> {
    text.map(|t| Label {
        ko: t.ko.to_owned(),
        en: t.en.to_owned(),
    })
}

impl From<&ShellPluginSpec> for Plugin {
    fn from(spec: &ShellPluginSpec) -> Self {
        Self {
            id: spec.id.to_owned(),
            name: spec.name.to_owned(),
            executable: spec.executable.to_owned(),
            item_type: spec.item_type.to_owned(),
            env: spec
                .env
                .iter()
                .map(|e| EnvSlot {
                    name: e.name.to_owned(),
                    field: e.field.to_owned(),
                    label: label(e.label.as_ref()),
                })
                .collect(),
            file: spec
                .files
                .iter()
                .map(|f| FileSlot {
                    env: f.env.to_owned(),
                    field: f.field.to_owned(),
                    base: f.base.map(str::to_owned),
                    template: f.template.to_owned(),
                })
                .collect(),
        }
    }
}

impl Plugin {
    // 타입에 없는 칸은 사용자가 영어 이름으로 만든 사용자 정의 칸을 가리킨다. 참조는 칸 이름을 대소문자 없이 맞춘다.
    fn field_ref(item: &str, field: &str, label: Option<&Label>) -> String {
        let name = label.map_or(field, |l| l.en.as_str());
        format!("{}/{name}", item.trim_end_matches('/'))
    }
}

fn custom_dir() -> Option<PathBuf> {
    config::path().and_then(|file| file.parent().map(|dir| dir.join("plugins")))
}

fn custom(id: &str) -> Result<Option<Plugin>, Failure> {
    let Some(file) = custom_dir().map(|dir| dir.join(format!("{id}.toml"))) else {
        return Ok(None);
    };
    let Ok(text) = fs::read_to_string(&file) else {
        return Ok(None);
    };
    let plugin: Plugin =
        toml::from_str(&text).map_err(|e| Failure::Usage(format!("{}: {e}", file.display())))?;
    if plugin.id != id {
        return Err(Failure::Usage(format!(
            "{} must declare id = \"{id}\"",
            file.display()
        )));
    }
    Ok(Some(plugin))
}

fn customs() -> Vec<Plugin> {
    let Some(dir) = custom_dir() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let path = e.path();
            (path.extension()? == "toml").then(|| path.file_stem()?.to_str().map(str::to_owned))?
        })
        .collect();
    ids.sort();
    ids.iter().filter_map(|id| custom(id).ok().flatten()).collect()
}

pub fn find(id: &str) -> Result<Plugin, Failure> {
    if let Some(plugin) = custom(id)? {
        return Ok(plugin);
    }
    registry::shell_plugin(id)
        .map(Plugin::from)
        .ok_or_else(|| Failure::Usage(format!("no plugin `{id}`; see vault plugin list")))
}

fn all() -> Vec<Plugin> {
    let mut plugins = customs();
    for spec in registry::shell_plugins() {
        if !plugins.iter().any(|p| p.id == spec.id) {
            plugins.push(Plugin::from(spec));
        }
    }
    plugins.sort_by(|a, b| a.id.cmp(&b.id));
    plugins
}

#[derive(Debug, Default)]
struct Setup {
    item: String,
    env: BTreeMap<String, String>,
}

fn setups() -> BTreeMap<String, Setup> {
    let doc = config::read();
    let Some(table) = doc.get("plugins").and_then(Item::as_table) else {
        return BTreeMap::new();
    };
    table
        .iter()
        .filter_map(|(id, entry)| {
            let item = entry.get("item")?.as_str()?.to_owned();
            let env = entry
                .get("env")
                .and_then(Item::as_table_like)
                .map_or_default(|t| {
                    t.iter()
                        .filter_map(|(k, v)| Some((k.to_owned(), v.as_str()?.to_owned())))
                        .collect()
                });
            Some((id.to_owned(), Setup { item, env }))
        })
        .collect()
}

pub fn installed() -> Vec<Plugin> {
    setups()
        .keys()
        .filter_map(|id| find(id).ok())
        .filter(|p| is_word(&p.executable))
        .collect()
}

fn is_word(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

pub fn command(matches: &clap::ArgMatches) -> Result<ExitCode, Failure> {
    let arg = |m: &clap::ArgMatches, name: &str| m.get_one::<String>(name).cloned().unwrap_or_default();
    match matches.subcommand() {
        Some(("list" | "ls", _)) => Ok(list()),
        Some(("add", sub)) if crate::providers::is_git_spec(&arg(sub, "plugin")) => {
            crate::providers::add_git(
                &arg(sub, "plugin"),
                sub.get_one::<String>("name").map(String::as_str),
            )
        }
        Some(("link", sub)) => crate::providers::link(
            &arg(sub, "path"),
            sub.get_one::<String>("name").map(String::as_str),
        ),
        Some(("fetch", _)) => crate::providers::fetch(),
        Some(("test", sub)) => crate::providers::test(&arg(sub, "name")),
        Some(("put", sub)) => crate::providers::put(&arg(sub, "provider"), &arg(sub, "key")),
        Some(("encrypt", sub)) => crate::providers::encrypt(&arg(sub, "provider")),
        Some(("add", sub)) => {
            let env: Vec<String> = sub
                .get_many::<String>("env")
                .into_iter()
                .flatten()
                .cloned()
                .collect();
            add(&arg(sub, "plugin"), &arg(sub, "item"), &env)
        }
        Some(("remove", sub)) => remove(&arg(sub, "plugin")),
        Some(("run", sub)) => {
            let args: Vec<String> = sub
                .get_many::<String>("command")
                .into_iter()
                .flatten()
                .cloned()
                .collect();
            run(&arg(sub, "plugin"), &args)
        }
        _ => Ok(output::fail("usage", "unknown plugin command", 2)),
    }
}

fn list() -> ExitCode {
    let setups = setups();
    let plugins: Vec<Value> = all()
        .iter()
        .map(|p| {
            let setup = setups.get(&p.id);
            let mut entry = json!({
                "id": p.id,
                "name": p.name,
                "executable": p.executable,
                "type": p.item_type,
                "env": p.env.iter().map(|e| e.name.as_str()).chain(p.file.iter().map(|f| f.env.as_str())).collect::<Vec<_>>(),
                "installed": setup.is_some(),
            });
            if let Some(setup) = setup {
                entry["item"] = json!(setup.item);
            }
            let needs: Vec<Value> = p
                .env
                .iter()
                .filter_map(|e| e.label.as_ref().map(|l| json!({ "en": l.en, "ko": l.ko })))
                .collect();
            if !needs.is_empty() {
                entry["custom_fields"] = json!(needs);
            }
            entry
        })
        .collect();
    output::print(&json!({ "plugins": plugins, "project": crate::providers::project_summary() }))
}

fn add(id: &str, item: &str, overrides: &[String]) -> Result<ExitCode, Failure> {
    let plugin = find(id)?;
    if item.is_empty() {
        return Err(Failure::Usage("--item vault://VAULT/ITEM is required".into()));
    }
    let address = Address::parse(item).map_err(|e| Failure::Usage(format!("--item: {e}")))?;
    if address.field.is_some() {
        return Err(Failure::Usage(
            "--item names an item, not a field: vault://VAULT/ITEM".into(),
        ));
    }
    let names: Vec<&str> = plugin.env.iter().map(|e| e.name.as_str()).collect();
    let mut env = Table::new();
    for pair in overrides {
        let Some((name, reference)) = pair.split_once('=') else {
            return Err(Failure::Usage("--env takes NAME=vault://...".into()));
        };
        if !names.contains(&name) {
            return Err(Failure::Usage(format!(
                "`{id}` does not pass `{name}`; it passes {}",
                names.join(", ")
            )));
        }
        Address::parse(reference).map_err(|e| Failure::Usage(format!("--env {name}: {e}")))?;
        env.insert(name, value(reference));
    }
    let mut doc = config::read();
    if !doc.contains_key("plugins") {
        let mut plugins = Table::new();
        plugins.set_implicit(true);
        doc.insert("plugins", Item::Table(plugins));
    }
    let mut entry = Table::new();
    entry.insert("item", value(item));
    if !env.is_empty() {
        entry.insert("env", Item::Table(env));
    }
    if let Some(plugins) = doc.get_mut("plugins").and_then(Item::as_table_mut) {
        plugins.insert(id, Item::Table(entry));
    }
    config::write(&doc)?;
    Ok(output::print(&json!({
        "plugin": id,
        "item": item,
        "wraps": plugin.executable,
        "next": "open a new shell, or run: eval \"$(vault activate zsh)\"",
    })))
}

fn remove(id: &str) -> Result<ExitCode, Failure> {
    let mut doc = config::read();
    let removed = doc
        .get_mut("plugins")
        .and_then(Item::as_table_mut)
        .and_then(|t| t.remove(id))
        .is_some();
    if !removed {
        return Err(Failure::Usage(format!("`{id}` is not set up")));
    }
    config::write(&doc)?;
    Ok(output::print(&json!({ "plugin": id, "removed": true })))
}

fn expand_home(path: &str) -> Option<PathBuf> {
    match path.strip_prefix("~/") {
        Some(rest) => std::env::var_os("HOME").map(|home| PathBuf::from(home).join(rest)),
        None => Some(PathBuf::from(path)),
    }
}

pub fn extra(plugin: &Plugin, setup_item: &str, overrides: &BTreeMap<String, String>) -> Extra {
    let mut extra = Extra::default();
    for slot in &plugin.env {
        let reference = overrides
            .get(&slot.name)
            .cloned()
            .unwrap_or_else(|| Plugin::field_ref(setup_item, &slot.field, slot.label.as_ref()));
        extra.env.insert(slot.name.clone(), reference);
    }
    for slot in &plugin.file {
        extra.files.push(ExtraFile {
            env: slot.env.clone(),
            reference: overrides
                .get(&slot.env)
                .cloned()
                .unwrap_or_else(|| Plugin::field_ref(setup_item, &slot.field, None)),
            base: slot.base.as_deref().and_then(expand_home),
            template: slot.template.clone(),
        });
    }
    extra
}

fn run(id: &str, args: &[String]) -> Result<ExitCode, Failure> {
    let plugin = find(id)?;
    let setups = setups();
    let Some(setup) = setups.get(id) else {
        return Err(Failure::Usage(format!(
            "`{id}` is not set up; run: vault plugin add {id} --item vault://VAULT/ITEM"
        )));
    };
    let mut command_line = vec![plugin.executable.clone()];
    command_line.extend(args.iter().cloned());
    refs::run_with(
        &command_line,
        true,
        None,
        &extra(&plugin, &setup.item, &setup.env),
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{Plugin, extra, find};

    #[test]
    fn every_builtin_loads_and_points_at_the_item() {
        for spec in vault_core::registry::shell_plugins() {
            let plugin = Plugin::from(spec);
            let extra = extra(&plugin, "vault://개인/Tool", &BTreeMap::new());
            assert!(!extra.env.is_empty() || !extra.files.is_empty(), "{}", plugin.id);
            for reference in extra.env.values().chain(extra.files.iter().map(|f| &f.reference)) {
                assert!(reference.starts_with("vault://개인/Tool/"), "{reference}");
            }
        }
    }

    #[test]
    fn custom_fields_use_their_english_name_and_overrides_win() -> Result<(), crate::refs::Failure> {
        let aws = find("aws")?;
        let overrides = BTreeMap::from([(
            "AWS_SECRET_ACCESS_KEY".to_owned(),
            "vault://회사/AWS 관리자/비밀 키".to_owned(),
        )]);
        let extra = extra(&aws, "vault://개인/AWS", &overrides);
        assert_eq!(extra.env["AWS_ACCESS_KEY_ID"], "vault://개인/AWS/Access key ID");
        assert_eq!(
            extra.env["AWS_SECRET_ACCESS_KEY"],
            "vault://회사/AWS 관리자/비밀 키"
        );
        Ok(())
    }

    #[test]
    fn npm_gets_a_config_file_on_top_of_the_users() -> Result<(), crate::refs::Failure> {
        let npm = find("npm")?;
        let extra = extra(&npm, "vault://개인/npm", &BTreeMap::new());
        assert_eq!(extra.files[0].env, "NPM_CONFIG_USERCONFIG");
        assert!(extra.files[0].template.contains("{value}"));
        Ok(())
    }
}
