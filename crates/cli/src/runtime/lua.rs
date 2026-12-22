use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use mlua::{Function, Lua, LuaOptions, LuaSerdeExt, StdLib, Table, Value as LuaValue};
use serde_json::Value;

use super::RuntimeError as PluginError;

const MEMORY_LIMIT: usize = 64 * 1024 * 1024;

// Lua 플러그인 하나. 파일 IO, os, package는 열지 않고, 바깥과는 vault.http, vault.cmd로만 닿는다.
pub struct LuaPlugin {
    lua: Lua,
    module: Table,
    name: String,
}

impl LuaPlugin {
    pub fn load(name: &str, source: &str) -> Result<Self, PluginError> {
        let lua = Lua::new_with(
            StdLib::TABLE | StdLib::STRING | StdLib::MATH | StdLib::UTF8,
            LuaOptions::default(),
        )
        .map_err(|e| PluginError::Lua(name.to_owned(), e.to_string()))?;
        let fail = |e: mlua::Error| PluginError::Lua(name.to_owned(), e.to_string());
        lua.set_memory_limit(MEMORY_LIMIT).map_err(fail)?;
        let globals = lua.globals();
        for unsafe_global in ["dofile", "loadfile", "collectgarbage"] {
            globals.set(unsafe_global, LuaValue::Nil).map_err(fail)?;
        }
        globals.set("vault", helpers(&lua, name).map_err(fail)?).map_err(fail)?;
        let module: Table = lua
            .load(source)
            .set_name(format!("@{name}"))
            .eval()
            .map_err(fail)?;
        Ok(Self {
            lua,
            module,
            name: name.to_owned(),
        })
    }

    pub fn has(&self, function: &str) -> bool {
        self.module.get::<Function>(function).is_ok()
    }

    pub fn call(&self, function: &str, args: &[Value]) -> Result<Value, PluginError> {
        let fail = |e: mlua::Error| PluginError::Lua(self.name.clone(), e.to_string());
        let f: Function = self
            .module
            .get(function)
            .map_err(|_| PluginError::Missing(self.name.clone(), function.to_owned()))?;
        let args = args
            .iter()
            .map(|a| self.lua.to_value(a))
            .collect::<Result<mlua::MultiValue, _>>()
            .map_err(fail)?;
        let out: LuaValue = f.call(args).map_err(fail)?;
        self.lua.from_value(out).map_err(fail)
    }
}

fn helpers(lua: &Lua, plugin: &str) -> mlua::Result<Table> {
    let vault = lua.create_table()?;

    let json = lua.create_table()?;
    json.set(
        "encode",
        lua.create_function(|lua, value: LuaValue| {
            let value: Value = lua.from_value(value)?;
            serde_json::to_string(&value).map_err(mlua::Error::external)
        })?,
    )?;
    json.set(
        "decode",
        lua.create_function(|lua, text: String| {
            let value: Value = serde_json::from_str(&text).map_err(mlua::Error::external)?;
            lua.to_value(&value)
        })?,
    )?;
    vault.set("json", json)?;

    let b64 = lua.create_table()?;
    b64.set("encode", lua.create_function(|_, text: mlua::String| Ok(STANDARD.encode(text.as_bytes())))?)?;
    b64.set(
        "decode",
        lua.create_function(|lua, text: String| {
            let bytes = STANDARD.decode(text.trim()).map_err(mlua::Error::external)?;
            lua.create_string(bytes)
        })?,
    )?;
    vault.set("base64", b64)?;

    let name = plugin.to_owned();
    // 플러그인 로그는 stderr로만 나간다. 값이 섞이지 않게 실행 결과 가리기와 같은 곳을 지난다.
    vault.set(
        "log",
        lua.create_function(move |_, message: String| {
            let _ = writeln!(std::io::stderr(), "vault plugin {name}: {message}");
            Ok(())
        })?,
    )?;

    vault.set("http", lua.create_function(http)?)?;
    vault.set("cmd", lua.create_function(cmd)?)?;
    Ok(vault)
}

// vault.http{ method = "GET", url = "https://...", headers = {...}, body = "..." } -> { status, body, headers }
fn http(lua: &Lua, request: Table) -> mlua::Result<Table> {
    let url: String = request.get("url")?;
    if !url.starts_with("https://") && !url.starts_with("http://127.0.0.1") && !url.starts_with("http://localhost") {
        return Err(mlua::Error::external("vault.http only talks https (or localhost)"));
    }
    let method: String = request.get::<Option<String>>("method")?.unwrap_or_else(|| "GET".into());
    let body: Option<String> = request.get("body")?;
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .build()
        .new_agent();
    let mut builder = ureq::http::Request::builder().method(method.as_str()).uri(&url);
    if let Some(headers) = request.get::<Option<Table>>("headers")? {
        for pair in headers.pairs::<String, String>() {
            let (k, v) = pair?;
            builder = builder.header(k, v);
        }
    }
    let req = builder
        .body(body.unwrap_or_default())
        .map_err(mlua::Error::external)?;
    let mut response = agent.run(req).map_err(mlua::Error::external)?;
    let out = lua.create_table()?;
    out.set("status", response.status().as_u16())?;
    let headers = lua.create_table()?;
    for (k, v) in response.headers() {
        if let Ok(v) = v.to_str() {
            headers.set(k.as_str(), v)?;
        }
    }
    out.set("headers", headers)?;
    let text = response
        .body_mut()
        .with_config()
        .limit(4 * 1024 * 1024)
        .read_to_string()
        .map_err(mlua::Error::external)?;
    out.set("body", text)?;
    Ok(out)
}

// vault.cmd{ "doppler", "secrets", "get", "X", stdin = "..." } -> { code, stdout, stderr }
fn cmd(lua: &Lua, spec: Table) -> mlua::Result<Table> {
    let argv: Vec<String> = spec.sequence_values::<String>().collect::<mlua::Result<_>>()?;
    let Some((program, args)) = argv.split_first() else {
        return Err(mlua::Error::external("vault.cmd needs a program"));
    };
    let stdin: Option<String> = spec.get("stdin")?;
    let mut child = Command::new(program)
        .args(args)
        .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(mlua::Error::external)?;
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        pipe.write_all(text.as_bytes()).map_err(mlua::Error::external)?;
    }
    let output = child.wait_with_output().map_err(mlua::Error::external)?;
    let out = lua.create_table()?;
    out.set("code", output.status.code())?;
    out.set("stdout", lua.create_string(&output.stdout)?)?;
    out.set("stderr", lua.create_string(&output.stderr)?)?;
    Ok(out)
}
