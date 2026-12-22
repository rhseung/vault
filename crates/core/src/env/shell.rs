use std::collections::BTreeMap;
use std::fmt::Write as _;

use zeroize::Zeroizing;

use super::manifest::{Entry, ShellLoad};
use crate::registry::AgentPolicy;

pub const LOADED_VAR: &str = "__VAULT_LOADED";
pub const STATE_VAR: &str = "__VAULT_STATE";
pub const LOCKED_VAR: &str = "__VAULT_LOCKED_DIR";
pub const SECRET_KEYS_VAR: &str = "__VAULT_SECRET_KEYS";

// 에이전트가 띄운 셸에서 자기를 알리는 환경 변수. 호출자 확인(데몬)과 함께 본다.
pub const AGENT_VARS: &[(&str, &str)] = &[
    ("CLAUDECODE", "claude-code"),
    ("CODEX_SANDBOX", "codex"),
    ("CURSOR_AGENT", "cursor"),
    ("GEMINI_CLI", "gemini"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    Zsh,
    Fish,
}

impl Shell {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "zsh" => Some(Self::Zsh),
            "fish" => Some(Self::Fish),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verbosity {
    None,
    Normal,
    Debug,
}

impl Verbosity {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "none" => Some(Self::None),
            "normal" => Some(Self::Normal),
            "debug" => Some(Self::Debug),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    Policy(AgentPolicy),
    ShellOff,
    Plain,
    AgentShell,
}

impl Skip {
    pub fn reason(self) -> String {
        match self {
            Self::Policy(policy) => format!("agent = {}", policy_name(policy)),
            Self::ShellOff => "shell = false".into(),
            Self::Plain => "[shell] load = \"plain\"".into(),
            Self::AgentShell => "agent shell".into(),
        }
    }
}

fn policy_name(policy: AgentPolicy) -> &'static str {
    match policy {
        AgentPolicy::Deny => "deny",
        AgentPolicy::Proxy => "proxy",
        AgentPolicy::Exec => "exec",
        AgentPolicy::Read => "read",
    }
}

// 4.4절 표: proxy·deny는 사람 셸에도 안 올리고, 에이전트 셸에는 비밀이 아닌 값만 올린다.
pub fn admit(entry: &Entry, load: ShellLoad, agent_shell: bool) -> Result<(), Skip> {
    if !entry.shell {
        return Err(Skip::ShellOff);
    }
    if !entry.is_secret() {
        return Ok(());
    }
    if load == ShellLoad::Plain {
        return Err(Skip::Plain);
    }
    if matches!(entry.agent, AgentPolicy::Proxy | AgentPolicy::Deny) {
        return Err(Skip::Policy(entry.agent));
    }
    if agent_shell {
        return Err(Skip::AgentShell);
    }
    Ok(())
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub changed: Vec<String>,
    pub removed: Vec<String>,
    pub loaded: Vec<String>,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.removed.is_empty()
    }
}

pub fn plan(
    desired: &BTreeMap<String, Zeroizing<String>>,
    previously: &[String],
    current: &dyn Fn(&str) -> Option<Zeroizing<String>>,
) -> Plan {
    let changed = desired
        .iter()
        .filter(|(name, value)| current(name).is_none_or(|now| now.as_str() != value.as_str()))
        .map(|(name, _)| name.clone())
        .collect();
    let removed = previously
        .iter()
        .filter(|name| !desired.contains_key(*name))
        .cloned()
        .collect();
    Plan {
        changed,
        removed,
        loaded: desired.keys().cloned().collect(),
    }
}

pub fn summary(plan: &Plan, width: usize) -> Option<String> {
    if plan.is_empty() {
        return None;
    }
    let mut head = String::from("vault:");
    if !plan.changed.is_empty() {
        let _ = write!(head, " +{}", plan.changed.len());
    }
    if !plan.removed.is_empty() {
        let _ = write!(head, " -{}", plan.removed.len());
    }
    let mut line = head;
    let mut first = true;
    for name in plan.changed.iter().chain(&plan.removed) {
        let piece = if first {
            format!(" {name}")
        } else {
            format!(", {name}")
        };
        if line.chars().count() + piece.chars().count() > width.saturating_sub(4) {
            line.push_str(if first { " ..." } else { ", ..." });
            return Some(line);
        }
        line.push_str(&piece);
        first = false;
    }
    Some(line)
}

pub fn quote(shell: Shell, value: &str) -> Zeroizing<String> {
    let mut out = Zeroizing::new(String::with_capacity(value.len() + 2));
    out.push('\'');
    for c in value.chars() {
        match (shell, c) {
            (Shell::Zsh, '\'') => out.push_str("'\\''"),
            (Shell::Fish, '\'' | '\\') => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out.push('\'');
    out
}

pub fn export(shell: Shell, name: &str, value: &str) -> Zeroizing<String> {
    let value = quote(shell, value);
    Zeroizing::new(match shell {
        Shell::Zsh => format!("export {name}={};\n", value.as_str()),
        Shell::Fish => format!("set -gx {name} {};\n", value.as_str()),
    })
}

pub fn unset(shell: Shell, name: &str) -> String {
    match shell {
        Shell::Zsh => format!("unset {name};\n"),
        Shell::Fish => format!("set -e {name};\n"),
    }
}

pub fn activate(shell: Shell) -> &'static str {
    match shell {
        Shell::Zsh => ZSH,
        Shell::Fish => FISH,
    }
}

// vault agent setup으로 등록한 에이전트 명령은 셸에 올린 시크릿을 뺀 환경에서 띄운다.
pub fn wrap_agent(shell: Shell, command: &str) -> String {
    match shell {
        Shell::Zsh => format!(
            "{command}() {{\n  local -a _vault_unset\n  local _vault_key\n  for _vault_key in ${{(s:,:)__VAULT_SECRET_KEYS}}; do _vault_unset+=(-u \"$_vault_key\"); done\n  env \"${{_vault_unset[@]}}\" {command} \"$@\"\n}}\n"
        ),
        Shell::Fish => format!(
            "function {command}\n    set -l _vault_unset\n    for _vault_key in (string split , -- $__VAULT_SECRET_KEYS)\n        test -n \"$_vault_key\"; and set -a _vault_unset -u $_vault_key\n    end\n    env $_vault_unset {command} $argv\nend\n"
        ),
    }
}

// 플러그인을 단 도구는 셸 함수로 감싸 `vault plugin run`을 거치게 한다. 실행 파일 자체는 PATH에서 찾는다.
pub fn wrap_plugin(shell: Shell, plugin: &str, executable: &str) -> String {
    match shell {
        Shell::Zsh => format!("{executable}() {{\n  command vault plugin run {plugin} -- \"$@\"\n}}\n"),
        Shell::Fish => {
            format!("function {executable}\n    command vault plugin run {plugin} -- $argv\nend\n")
        }
    }
}

pub fn deactivate(shell: Shell, loaded: &[String]) -> String {
    let mut out = String::new();
    for name in loaded
        .iter()
        .map(String::as_str)
        .chain([LOADED_VAR, STATE_VAR, LOCKED_VAR])
    {
        out.push_str(&unset(shell, name));
    }
    out.push_str(match shell {
        Shell::Zsh => {
            "precmd_functions=(${precmd_functions:#_vault_hook});\nchpwd_functions=(${chpwd_functions:#_vault_hook});\nunfunction _vault_hook vault 2>/dev/null;\n"
        }
        Shell::Fish => "functions -e __vault_hook __vault_cd vault;\n",
    });
    out
}

const ZSH: &str = r#"_vault_hook() {
  trap -- '' SIGINT
  eval "$(command vault hook-env --shell zsh)"
  trap - SIGINT
}
typeset -ag precmd_functions chpwd_functions
if (( ! ${precmd_functions[(I)_vault_hook]} )); then
  precmd_functions=(_vault_hook $precmd_functions)
fi
if (( ! ${chpwd_functions[(I)_vault_hook]} )); then
  chpwd_functions=(_vault_hook $chpwd_functions)
fi
vault() {
  case "$1" in
    unlock) command vault "$@" && _vault_hook ;;
    deactivate) eval "$(command vault deactivate --shell zsh)" ;;
    *) command vault "$@" ;;
  esac
}
"#;

const FISH: &str = r"function __vault_hook --on-event fish_prompt
    command vault hook-env --shell fish | source
end
function __vault_cd --on-variable PWD
    __vault_hook
end
function vault
    switch $argv[1]
        case unlock
            command vault $argv; and __vault_hook
        case deactivate
            command vault deactivate --shell fish | source
        case '*'
            command vault $argv
    end
end
";

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use zeroize::Zeroizing;

    use super::{Shell, Skip, admit, export, plan, summary};
    use crate::env::manifest::{Manifest, ManifestError, ShellLoad};
    use crate::registry::AgentPolicy;

    #[test]
    fn admits_by_policy_and_shell() -> Result<(), ManifestError> {
        let manifest = Manifest::parse(
            r#"[env]
A = { value = "x" }
B = { ref = "vault://p/b" }
C = { ref = "vault://p/c", agent = "proxy" }
D = { ref = "vault://p/d", shell = false }
"#,
        )?;
        let env = &manifest.env;
        assert_eq!(admit(&env["A"], ShellLoad::Plain, true), Ok(()));
        assert_eq!(admit(&env["B"], ShellLoad::Policy, false), Ok(()));
        assert_eq!(admit(&env["B"], ShellLoad::Policy, true), Err(Skip::AgentShell));
        assert_eq!(admit(&env["B"], ShellLoad::Plain, false), Err(Skip::Plain));
        assert_eq!(
            admit(&env["C"], ShellLoad::Policy, false),
            Err(Skip::Policy(AgentPolicy::Proxy))
        );
        assert_eq!(admit(&env["D"], ShellLoad::Policy, false), Err(Skip::ShellOff));
        Ok(())
    }

    #[test]
    fn plans_and_summarizes() {
        let desired: BTreeMap<String, Zeroizing<String>> = [("A", "1"), ("B", "2"), ("C", "3")]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), Zeroizing::new(v.to_owned())))
            .collect();
        let current = |name: &str| (name == "A").then(|| Zeroizing::new("1".to_owned()));
        let plan = plan(&desired, &["A".into(), "Z".into()], &current);
        assert_eq!(plan.changed, vec!["B", "C"]);
        assert_eq!(plan.removed, vec!["Z"]);
        assert_eq!(summary(&plan, 80).as_deref(), Some("vault: +2 -1 B, C, Z"));
        assert_eq!(summary(&plan, 18).as_deref(), Some("vault: +2 -1 B, ..."));
    }

    #[test]
    fn quotes_values() {
        assert_eq!(export(Shell::Zsh, "A", "it's").as_str(), "export A='it'\\''s';\n");
        assert_eq!(
            export(Shell::Fish, "A", "a\\'b").as_str(),
            "set -gx A 'a\\\\\\'b';\n"
        );
    }

    #[test]
    fn sdks_know_the_same_agents() {
        let sdks = [
            include_str!("../../../../sdk/typescript/src/index.ts"),
            include_str!("../../../../sdk/python/vault_sdk/__init__.py"),
            include_str!("../../../../sdk/swift/Sources/VaultSDK/Vault.swift"),
        ];
        for sdk in sdks {
            for (var, name) in super::AGENT_VARS {
                assert!(
                    sdk.contains(&format!("\"{var}\"")) && sdk.contains(&format!("\"{name}\"")),
                    "{var}"
                );
            }
        }
    }
}
