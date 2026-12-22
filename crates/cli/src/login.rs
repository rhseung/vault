use std::fmt::Write as _;
use std::net::TcpStream;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};
use vault_autofill::analyze::analyze;
use vault_autofill::classify::FieldHints;
use vault_core::registry::Caller;
use vault_core::wire::{Request, Response};
use zeroize::Zeroizing;

use crate::client::Transport;

const READ_TIMEOUT: Duration = Duration::from_secs(15);
const APPROVAL_WAIT: Duration = Duration::from_secs(120);
const PAGE_WAIT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(300);
const ROUNDS: usize = 3;

pub struct Options<'a> {
    pub cdp: &'a str,
    pub site: Option<&'a str>,
    pub item: Option<&'a str>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Slot {
    User,
    Password,
    Code,
}

impl Slot {
    fn of(kind: &str) -> Option<Self> {
        match kind {
            "username" | "email" => Some(Self::User),
            "current-password" => Some(Self::Password),
            "one-time-code" => Some(Self::Code),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::User => "username",
            Self::Password => "password",
            Self::Code => "one-time code",
        }
    }
}

struct Values {
    title: String,
    user: Zeroizing<String>,
    password: Option<Zeroizing<String>>,
    code: Option<Zeroizing<String>>,
}

impl Values {
    fn get(&self, slot: Slot) -> Option<&str> {
        match slot {
            Slot::User => Some(self.user.as_str()).filter(|u| !u.is_empty()),
            Slot::Password => self.password.as_deref().map(String::as_str),
            Slot::Code => self.code.as_deref().map(String::as_str),
        }
    }
}

// 값은 이 프로세스에서 브라우저로만 간다. 돌려주는 것은 어느 칸을 채웠는지뿐이다.
pub fn login(
    transport: &mut impl Transport,
    caller: &Caller,
    options: &Options<'_>,
) -> Result<Value, String> {
    let mut browser = Cdp::connect(&browser_socket(options.cdp)?)?;
    let target = pick_page(&mut browser, options.site)?;
    let session = browser
        .call(
            None,
            "Target.attachToTarget",
            &json!({ "targetId": target.id, "flatten": true }),
        )?
        .get("sessionId")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or("the browser did not attach to the page")?;
    let page = Page {
        cdp: &mut browser,
        session,
    };
    run(transport, caller, page, options.item)
}

struct Page<'a> {
    cdp: &'a mut Cdp,
    session: String,
}

impl Page<'_> {
    fn evaluate(&mut self, expression: &str) -> Result<Value, String> {
        let out = self.cdp.call(
            Some(&self.session),
            "Runtime.evaluate",
            &json!({ "expression": expression, "returnByValue": true, "awaitPromise": true }),
        )?;
        if out.get("exceptionDetails").is_some() {
            return Err("the page threw while Vault read its form".into());
        }
        Ok(out["result"]["value"].clone())
    }

    fn form(&mut self) -> Result<(String, Vec<(usize, Slot)>), String> {
        let seen = self.evaluate(COLLECT)?;
        let url = seen["url"].as_str().unwrap_or_default().to_owned();
        let raw = seen["fields"].as_array().cloned().unwrap_or_default();
        let hints: Vec<FieldHints<'_>> = raw.iter().map(hints).collect();
        let analysis = analyze(Some(&url), &hints, &[]);
        let slots = analysis
            .guesses
            .iter()
            .enumerate()
            .filter_map(|(index, guess)| Some((index, Slot::of(guess.as_ref()?.kind)?)))
            .collect();
        Ok((url, slots))
    }
}

fn run(
    transport: &mut impl Transport,
    caller: &Caller,
    mut page: Page<'_>,
    item: Option<&str>,
) -> Result<Value, String> {
    let (url, mut slots) = page.form()?;
    if slots.is_empty() {
        return Err("the page shows no login form".into());
    }
    let values = values(transport, caller, &url, item)?;
    let mut filled: Vec<Slot> = Vec::new();
    let mut rounds = 0;
    let mut current = url.clone();
    while rounds < ROUNDS {
        let ready: Vec<(usize, Slot, &str)> = slots
            .iter()
            .filter(|(_, slot)| !filled.contains(slot))
            .filter_map(|&(index, slot)| Some((index, slot, values.get(slot)?)))
            .collect();
        filled.extend(ready.iter().map(|&(_, slot, _)| slot));
        if ready.is_empty() {
            break;
        }
        rounds += 1;
        let script = fill_script(&ready);
        page.evaluate(&script)?;
        let before = slots.clone();
        let started = Instant::now();
        loop {
            thread::sleep(POLL);
            let (now, next) = page.form().unwrap_or_else(|_| (current.clone(), before.clone()));
            if now != current || next != before {
                current = now;
                slots = next;
                break;
            }
            if started.elapsed() > PAGE_WAIT {
                slots = Vec::new();
                break;
            }
        }
    }
    let missing: Vec<&str> = slots
        .iter()
        .filter(|(_, s)| !filled.contains(s))
        .map(|(_, s)| s.name())
        .collect();
    Ok(json!({
        "item": values.title,
        "site": host(&url),
        "filled": filled.iter().map(|s| s.name()).collect::<Vec<_>>(),
        "missing": missing,
        "now_at": host(&current),
    }))
}

fn hints(field: &Value) -> FieldHints<'_> {
    let text = |key: &str| field.get(key).and_then(Value::as_str).filter(|s| !s.is_empty());
    FieldHints {
        autocomplete: text("autocomplete"),
        input_type: text("type"),
        name: text("name"),
        id: text("id"),
        label: text("label"),
        aria_label: text("aria"),
        placeholder: text("placeholder"),
        max_length: field
            .get("maxLength")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok()),
        class_name: text("className"),
        read_only: field.get("readOnly").and_then(Value::as_bool).unwrap_or(false),
    }
}

fn host(url: &str) -> &str {
    url.split_once("://")
        .map_or(url, |(_, rest)| rest)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
}

// 값이 serde_json::Value에 복사되어 남지 않게 스크립트를 Zeroizing 문자열 하나로 짓는다.
fn fill_script(ready: &[(usize, Slot, &str)]) -> Zeroizing<String> {
    let mut script = Zeroizing::new(format!("({FILL})(["));
    for (n, &(index, _, value)) in ready.iter().enumerate() {
        if n > 0 {
            script.push(',');
        }
        let quoted = Zeroizing::new(serde_json::to_string(value).unwrap_or_default());
        let _ = write!(script, "{{\"index\":{index},\"value\":");
        script.push_str(&quoted);
        script.push('}');
    }
    script.push_str("])");
    script
}

fn values(
    transport: &mut impl Transport,
    caller: &Caller,
    url: &str,
    item: Option<&str>,
) -> Result<Values, String> {
    let claim = claim()?;
    let mut input = json!({ "url": url, "claim": claim.as_str() });
    if let Some(item) = item {
        input["item"] = json!(item);
    }
    let out = match send(transport, caller, "daemon.login", input)? {
        Response::NeedsApproval { id: Some(id), .. } => approved(transport, caller, &id, &claim)?,
        Response::Ok(_) => return Err("vaultd answered a sign-in without approval".into()),
        Response::NeedsApproval { message, .. } | Response::Error { message, .. } => return Err(message),
    };
    let Value::Object(mut out) = out else {
        return Err("vaultd sent no sign-in".into());
    };
    if let Some(Value::String(message)) = out.remove("error") {
        return Err(message);
    }
    let mut secret = |key: &str| match out.remove(key) {
        Some(Value::String(v)) => Some(Zeroizing::new(v)),
        _ => None,
    };
    Ok(Values {
        title: secret("title").map_or_default(|t| t.to_string()),
        user: secret("user").unwrap_or_default(),
        password: secret("password"),
        code: secret("code"),
    })
}

// 승인 결과를 받아 갈 열쇠. 출력하지 않으므로 요청 id만 아는 에이전트는 값을 받지 못한다.
fn claim() -> Result<Zeroizing<String>, String> {
    let mut bytes = Zeroizing::new([0u8; 24]);
    getrandom::fill(bytes.as_mut()).map_err(|_| "no randomness for the sign-in".to_owned())?;
    let mut out = Zeroizing::new(String::with_capacity(48));
    for b in bytes.iter() {
        let _ = write!(out, "{b:02x}");
    }
    Ok(out)
}

fn send(transport: &mut impl Transport, caller: &Caller, op: &str, input: Value) -> Result<Response, String> {
    transport
        .send(&Request {
            op: op.into(),
            input,
            caller: caller.clone(),
        })
        .map_err(|_| "vaultd is not running".to_owned())
}

fn approved(transport: &mut impl Transport, caller: &Caller, id: &str, claim: &str) -> Result<Value, String> {
    let started = Instant::now();
    while started.elapsed() < APPROVAL_WAIT {
        let Response::Ok(mut answer) = send(
            transport,
            caller,
            "daemon.approval",
            json!({ "id": id, "claim": claim }),
        )?
        else {
            return Err("the approval is gone".into());
        };
        match answer.get("status").and_then(Value::as_str) {
            Some("approved") => return Ok(answer.get_mut("result").map_or_default(Value::take)),
            Some("pending") => thread::sleep(POLL),
            _ => return Err("the person declined the sign-in".into()),
        }
    }
    Err("nobody approved the sign-in in time".into())
}

struct Target {
    id: String,
}

fn pick_page(browser: &mut Cdp, site: Option<&str>) -> Result<Target, String> {
    let targets = browser.call(None, "Target.getTargets", &json!({}))?;
    let pages: Vec<(String, String)> = targets["targetInfos"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["type"] == "page")
        .filter_map(|t| Some((t["targetId"].as_str()?.to_owned(), t["url"].as_str()?.to_owned())))
        .filter(|(_, url)| url.starts_with("http"))
        .collect();
    let wanted: Vec<&(String, String)> = match site {
        Some(site) => {
            let site = host(site).to_ascii_lowercase();
            pages
                .iter()
                .filter(|(_, url)| {
                    let h = host(url).to_ascii_lowercase();
                    h == site || h.ends_with(&format!(".{site}"))
                })
                .collect()
        }
        None => pages.iter().collect(),
    };
    match wanted.as_slice() {
        [(id, _)] => Ok(Target { id: id.clone() }),
        [] => Err("no open page matches; pass the site the browser is on".into()),
        many => Err(format!(
            "several pages are open ({}); pass the site to sign in to",
            many.iter().map(|(_, u)| host(u)).collect::<Vec<_>>().join(", ")
        )),
    }
}

// http://host:port 이면 /json/version에서 브라우저 소켓을 찾는다. ws:// 주소는 그대로 쓴다.
fn browser_socket(endpoint: &str) -> Result<String, String> {
    if endpoint.starts_with("ws://") {
        return Ok(endpoint.to_owned());
    }
    let base = endpoint.trim_end_matches('/');
    if !local(base) {
        return Err("the DevTools address must be on this machine".into());
    }
    // 환경의 프록시를 타면 로컬 DevTools 주소가 밖으로 나간다.
    let agent: ureq::Agent = ureq::Agent::config_builder().proxy(None).build().into();
    let text = agent
        .get(&format!("{base}/json/version"))
        .call()
        .map_err(|_| format!("no browser answers at {base}"))?
        .body_mut()
        .read_to_string()
        .map_err(|_| "the browser sent an unreadable answer".to_owned())?;
    let version: Value =
        serde_json::from_str(&text).map_err(|_| "the browser sent an unreadable answer".to_owned())?;
    version["webSocketDebuggerUrl"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "the browser gave no DevTools socket".into())
}

// 값을 다른 기기의 브라우저로 보내지 않는다.
fn local(address: &str) -> bool {
    let h = host(address);
    let name = h.rsplit_once(':').map_or(h, |(name, _)| name);
    matches!(name, "127.0.0.1" | "localhost" | "[::1]")
}

struct Cdp {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
    next: u64,
}

impl Cdp {
    fn connect(url: &str) -> Result<Self, String> {
        if !local(url) {
            return Err("the DevTools address must be on this machine".into());
        }
        let (socket, _) = tungstenite::connect(url).map_err(|_| format!("cannot open DevTools at {url}"))?;
        if let MaybeTlsStream::Plain(stream) = socket.get_ref() {
            stream
                .set_read_timeout(Some(READ_TIMEOUT))
                .map_err(|e| e.to_string())?;
        }
        Ok(Self { socket, next: 1 })
    }

    fn call(&mut self, session: Option<&str>, method: &str, params: &Value) -> Result<Value, String> {
        let id = self.next;
        self.next += 1;
        let mut message = json!({ "id": id, "method": method, "params": params });
        if let Some(session) = session {
            message["sessionId"] = json!(session);
        }
        let text = Zeroizing::new(message.to_string());
        self.socket
            .send(Message::text(text.as_str()))
            .map_err(|_| "the browser closed DevTools".to_owned())?;
        loop {
            let reply = self
                .socket
                .read()
                .map_err(|_| "the browser stopped answering".to_owned())?;
            let Message::Text(body) = reply else { continue };
            let Ok(reply) = serde_json::from_str::<Value>(body.as_str()) else {
                continue;
            };
            if reply.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if let Some(error) = reply.get("error") {
                return Err(format!(
                    "{method}: {}",
                    error["message"].as_str().unwrap_or("failed")
                ));
            }
            return Ok(reply.get("result").cloned().unwrap_or_default());
        }
    }
}

const COLLECT: &str = r#"(() => {
  const skip = new Set(["hidden", "submit", "button", "checkbox", "radio", "file", "image", "reset", "search", "range", "color"]);
  const label = (el) => {
    const own = el.labels && el.labels[0] ? el.labels[0].innerText : "";
    const by = el.getAttribute("aria-labelledby");
    const named = by ? (document.getElementById(by) || {}).innerText || "" : "";
    return (own || named).trim().slice(0, 120) || null;
  };
  const fields = [];
  for (const el of document.querySelectorAll("input")) {
    const type = (el.getAttribute("type") || "text").toLowerCase();
    const box = el.getBoundingClientRect();
    if (skip.has(type) || el.disabled || box.width === 0 || box.height === 0) continue;
    el.setAttribute("data-vault-login", String(fields.length));
    fields.push({
      type, name: el.name || null, id: el.id || null, autocomplete: el.getAttribute("autocomplete"),
      label: label(el), aria: el.getAttribute("aria-label"), placeholder: el.placeholder || null,
      maxLength: el.maxLength > 0 ? el.maxLength : null, className: typeof el.className === "string" ? el.className : null,
      readOnly: el.readOnly,
    });
  }
  return { url: location.href, fields };
})()"#;

// 값을 넣은 뒤 바로 보낸다. 페이지에 값이 머무는 시간을 줄인다.
const FILL: &str = r#"(fill) => {
  let last = null;
  for (const { index, value } of fill) {
    const el = document.querySelector(`[data-vault-login="${index}"]`);
    if (!el) continue;
    const setter = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(el), "value").set;
    el.focus();
    setter.call(el, value);
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
    last = el;
  }
  if (!last) return false;
  const form = last.form;
  const button = form && form.querySelector('button[type="submit"], input[type="submit"], button:not([type])');
  if (button) button.click();
  else if (form && form.requestSubmit) form.requestSubmit();
  else {
    for (const type of ["keydown", "keypress", "keyup"]) {
      last.dispatchEvent(new KeyboardEvent(type, { key: "Enter", code: "Enter", keyCode: 13, bubbles: true }));
    }
  }
  return true;
}"#;

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Slot, hints, host, local};

    #[test]
    fn only_local_devtools() {
        assert!(local("http://127.0.0.1:9222"));
        assert!(local("ws://localhost:9222/devtools/browser/abc"));
        assert!(!local("http://192.168.0.4:9222"));
        assert!(!local("ws://evil.example:9222/devtools/browser/abc"));
    }

    #[test]
    fn hosts() {
        assert_eq!(host("https://github.com/login?x=1"), "github.com");
        assert_eq!(host("github.com"), "github.com");
    }

    #[test]
    fn a_login_form_maps_to_slots() {
        let fields = [
            json!({ "type": "text", "name": "login", "autocomplete": "username" }),
            json!({ "type": "password", "name": "password" }),
            json!({ "type": "text", "name": "app_otp", "autocomplete": "one-time-code" }),
        ];
        let hints: Vec<_> = fields.iter().map(hints).collect();
        let analysis = vault_autofill::analyze::analyze(Some("https://github.com/login"), &hints, &[]);
        let slots: Vec<Option<Slot>> = analysis
            .guesses
            .iter()
            .map(|g| g.as_ref().and_then(|g| Slot::of(g.kind)))
            .collect();
        assert_eq!(slots, [Some(Slot::User), Some(Slot::Password), Some(Slot::Code)]);
    }
}
