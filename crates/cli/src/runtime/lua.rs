use std::io::Write;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use mlua::{Function, Lua, LuaOptions, LuaSerdeExt, StdLib, Table, Value as LuaValue};
use serde_json::Value;

use super::RuntimeError;

const MEMORY_LIMIT: usize = 64 * 1024 * 1024;
const BODY_LIMIT: u64 = 4 * 1024 * 1024;

// 파일 IO, os, package, debug는 열지 않는다. 바깥과는 vault.http와 vault.cmd로만 닿는다.
pub struct LuaPlugin {
    lua: Lua,
    module: Table,
    name: String,
}

impl LuaPlugin {
    pub fn load(name: &str, source: &str) -> Result<Self, RuntimeError> {
        let fail = |e: mlua::Error| RuntimeError::Lua(name.to_owned(), e.to_string());
        let lua = Lua::new_with(
            StdLib::TABLE | StdLib::STRING | StdLib::MATH | StdLib::UTF8,
            LuaOptions::default(),
        )
        .map_err(fail)?;
        lua.set_memory_limit(MEMORY_LIMIT).map_err(fail)?;
        let globals = lua.globals();
        for global in ["dofile", "loadfile", "load", "collectgarbage"] {
            globals.set(global, LuaValue::Nil).map_err(fail)?;
        }
        globals
            .set("vault", helpers(&lua, name).map_err(fail)?)
            .map_err(fail)?;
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

    pub fn call(&self, function: &str, args: &[&Value]) -> Result<Value, RuntimeError> {
        let fail = |e: mlua::Error| RuntimeError::Lua(self.name.clone(), e.to_string());
        let f: Function = self
            .module
            .get(function)
            .map_err(|_| RuntimeError::Missing(self.name.clone(), function.to_owned()))?;
        let args = args
            .iter()
            .map(|a| self.lua.to_value(a))
            .collect::<Result<mlua::MultiValue, _>>()
            .map_err(fail)?;
        let out: LuaValue = f.call(args).map_err(fail)?;
        if out.is_nil() {
            return Ok(Value::Null);
        }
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
    b64.set(
        "encode",
        lua.create_function(|_, text: mlua::LuaString| Ok(STANDARD.encode(text.as_bytes())))?,
    )?;
    b64.set(
        "decode",
        lua.create_function(|lua, text: String| {
            let bytes = STANDARD.decode(text.trim()).map_err(mlua::Error::external)?;
            lua.create_string(bytes)
        })?,
    )?;
    vault.set("base64", b64)?;

    let name = plugin.to_owned();
    vault.set(
        "log",
        lua.create_function(move |_, message: String| {
            let _ = writeln!(std::io::stderr(), "vault: {name}: {message}");
            Ok(())
        })?,
    )?;
    vault.set(
        "http",
        lua.create_function(|lua, request: Table| http(lua, &request))?,
    )?;
    vault.set("cmd", lua.create_function(|lua, spec: Table| cmd(lua, &spec))?)?;
    Ok(vault)
}

fn local(url: &str) -> bool {
    ["http://127.0.0.1", "http://localhost", "http://[::1]"]
        .iter()
        .any(|prefix| {
            url.strip_prefix(prefix)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with([':', '/']))
        })
}

// vault.http{ method, url, headers, body } -> { status, headers, body }. 평문 http는 이 기기 안에서만 받는다.
fn http(lua: &Lua, request: &Table) -> mlua::Result<Table> {
    let url: String = request.get("url")?;
    if !url.starts_with("https://") && !local(&url) {
        return Err(mlua::Error::external("vault.http needs https"));
    }
    let method: String = request
        .get::<Option<String>>("method")?
        .unwrap_or_else(|| "GET".into());
    let body: Option<String> = request.get("body")?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .build()
        .into();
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
        .limit(BODY_LIMIT)
        .read_to_string()
        .map_err(mlua::Error::external)?;
    out.set("body", text)?;
    Ok(out)
}

// vault.cmd{ "doppler", "secrets", "get", "X", stdin = "..." } -> { code, stdout, stderr }
fn cmd(lua: &Lua, spec: &Table) -> mlua::Result<Table> {
    let argv: Vec<String> = spec.sequence_values::<String>().collect::<mlua::Result<_>>()?;
    let stdin: Option<String> = spec.get("stdin")?;
    let output = super::exec(&argv, stdin.as_deref()).map_err(mlua::Error::external)?;
    let out = lua.create_table()?;
    out.set("code", output.status.code())?;
    out.set("stdout", lua.create_string(&output.stdout)?)?;
    out.set("stderr", lua.create_string(&output.stderr)?)?;
    Ok(out)
}
