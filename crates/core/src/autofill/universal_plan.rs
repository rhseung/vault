use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::query;

use super::universal_memory::{self as memory, Method};
use crate::items::layout;
use crate::items::structured::{text, websites};
use crate::model::{Item, ItemId, State};
use crate::registry::{Env, OpError, fill_kinds};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Focus {
    // AXSecureTextField
    #[serde(default)]
    pub secure: bool,
    // 칸의 라벨, placeholder, AX 설명을 이어 붙인 것
    #[serde(default)]
    pub label: String,
    // 같은 창에 아이디 칸이 있는가(포커스가 비밀번호 칸일 때)
    #[serde(default)]
    pub username_nearby: bool,
    // 같은 창에 비밀번호 칸이 있는가(포커스가 일반 칸일 때)
    #[serde(default)]
    pub password_nearby: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    pub app: String,
    #[serde(default)]
    pub app_name: String,
    pub url: Option<String>,
    #[serde(default)]
    pub window_title: String,
    pub focus: Focus,
    // IsSecureEventInputEnabled. 켜져 있으면 macOS가 키 입력 흉내를 막는다.
    #[serde(default)]
    pub secure_input: bool,
    // Chromium, Electron 앱. AX 트리를 기본으로 다 열지 않는다.
    #[serde(default)]
    pub electron: bool,
    // 헬퍼가 방금 이 앱에 채운 항목. 로그인 뒤 다시 누르면 2FA 코드를 채운다.
    pub recent: Option<ItemId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "fill", rename_all = "kebab-case")]
pub enum Fill {
    // 아이디 → Tab → 비밀번호
    Login,
    Username,
    Password,
    OneTimeCode,
    Kind { kind: String },
    // 입력 팔레트에서 필드 하나를 골라 넣는다.
    Field { field: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    Recent,
    Linked,
    Website,
    Title,
    Kind,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Candidate {
    pub item: ItemId,
    pub title: String,
    pub subtitle: String,
    pub reason: Reason,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    #[serde(flatten)]
    pub fill: Fill,
    pub candidates: Vec<Candidate>,
    // 후보가 분명하면 팔레트 없이 바로 채운다.
    pub direct: bool,
    // 팔레트에서 고른 항목을 이 앱에 연결할지 물을지
    pub ask_to_link: bool,
    // 차례로 시도할 방법. 셋 다 실패하면 숨김 클립보드에 넣는다.
    pub methods: Vec<Method>,
    pub manual_accessibility: bool,
}

#[query(
    id = "autofill.universal-plan",
    summary = "Decide what to fill in the focused box of a Mac app and how",
    access = "read"
)]
pub fn run(state: &State, input: Input, _env: &Env) -> Result<Output, OpError> {
    let app = memory::app(&input.app)?;
    let remembered = memory::get(state, &app);
    let recent = input
        .recent
        .as_ref()
        .and_then(|id| state.item(id))
        .filter(|item| item.trashed_ms.is_none());
    let fill = fill(&input, recent);
    let linked: Vec<ItemId> = remembered.as_ref().map_or_default(|m| m.items.clone());
    let candidates = candidates(state, &input, &fill, recent, &linked);
    let direct = match candidates.as_slice() {
        [only] => matches!(only.reason, Reason::Recent | Reason::Linked),
        [first, second, ..] => first.reason == Reason::Linked && second.reason != Reason::Linked,
        [] => false,
    };
    let login_like = !matches!(fill, Fill::Kind { .. });
    Ok(Output {
        ask_to_link: login_like && !direct,
        direct,
        methods: methods(&input, remembered.as_ref()),
        manual_accessibility: input.electron,
        candidates,
        fill,
    })
}

// 라벨이 가장 길게 맞는 채울 종류를 고른다. "새 비밀번호"가 "비밀번호"보다 먼저다.
pub fn classify(label: &str) -> Option<&'static str> {
    let label = label.to_lowercase();
    if label.trim().is_empty() {
        return None;
    }
    fill_kinds()
        .iter()
        .flat_map(|kind| kind.ko.iter().chain(kind.en).map(move |word| (kind.id, word)))
        .filter(|(_, word)| contains_word(&label, &word.to_lowercase()))
        .max_by_key(|(_, word)| word.chars().count())
        .map(|(id, _)| id)
}

fn contains_word(label: &str, word: &str) -> bool {
    label.match_indices(word).any(|(start, matched)| {
        let before = label[..start].chars().next_back();
        let after = label[start + matched.len()..].chars().next();
        let ascii_word = word.is_ascii();
        !ascii_word
            || (before.is_none_or(|c| !c.is_ascii_alphanumeric())
                && after.is_none_or(|c| !c.is_ascii_alphanumeric()))
    })
}

fn has_otp(item: &Item) -> bool {
    !text(item, "otp").is_empty()
}

// Apple Events로 입력을 받는 터미널. 프롬프트는 AX로 읽을 수 없어 비밀번호를 묻는 것으로 본다(sudo, ssh).
pub const TERMINALS: [&str; 2] = ["com.apple.Terminal", "com.googlecode.iterm2"];

fn is_terminal(app: &str) -> bool {
    TERMINALS.contains(&app)
}

fn fill(input: &Input, recent: Option<&Item>) -> Fill {
    let kind = classify(&input.focus.label);
    if kind == Some("one-time-code") {
        return Fill::OneTimeCode;
    }
    if !input.focus.secure && kind.is_none() && recent.is_some_and(has_otp) {
        return Fill::OneTimeCode;
    }
    if is_terminal(input.app.trim()) && kind.is_none() {
        return Fill::Password;
    }
    if input.focus.secure {
        return if input.focus.username_nearby {
            Fill::Login
        } else {
            Fill::Password
        };
    }
    match kind {
        Some("username" | "email") | None if input.focus.password_nearby => Fill::Login,
        Some("username" | "email") | None => Fill::Username,
        Some("current-password" | "new-password") => Fill::Password,
        Some(kind) => Fill::Kind {
            kind: kind.to_owned(),
        },
    }
}

fn host(url: &str) -> Option<String> {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?.split(':').next()?;
    (!host.is_empty()).then(|| host.trim_end_matches('.').to_lowercase())
}

// 등록 도메인 판별(공개 접미사 목록)은 autofill 크레이트에 있다. 여기서는 점 경계 접미사로만 맞춘다.
fn same_site(a: &str, b: &str) -> bool {
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    long == short || long.ends_with(&format!(".{short}"))
}

fn live_logins(state: &State) -> impl Iterator<Item = &Item> {
    state
        .items()
        .filter(|i| i.trashed_ms.is_none() && i.item_type == "login")
}

fn candidate(item: &Item, reason: Reason) -> Candidate {
    Candidate {
        item: item.id.clone(),
        title: item.title.clone(),
        subtitle: text(item, "username").to_owned(),
        reason,
    }
}

fn candidates(
    state: &State,
    input: &Input,
    fill: &Fill,
    recent: Option<&Item>,
    linked: &[ItemId],
) -> Vec<Candidate> {
    if let Fill::Kind { kind } = fill {
        return by_kind(state, kind);
    }
    let usable = |item: &Item| *fill != Fill::OneTimeCode || has_otp(item);
    let mut out: Vec<Candidate> = Vec::new();
    let push = |item: &Item, reason: Reason, out: &mut Vec<Candidate>| {
        if usable(item) && !out.iter().any(|c| c.item == item.id) {
            out.push(candidate(item, reason));
        }
    };
    if let Some(item) = recent {
        push(item, Reason::Recent, &mut out);
        if *fill == Fill::OneTimeCode && !out.is_empty() {
            return out;
        }
    }
    for id in linked {
        if let Some(item) = state.item(id).filter(|i| i.trashed_ms.is_none()) {
            push(item, Reason::Linked, &mut out);
        }
    }
    if let Some(page) = input.url.as_deref().and_then(host) {
        let mut found: Vec<&Item> = live_logins(state)
            .filter(|item| {
                websites(item)
                    .into_iter()
                    .filter_map(host)
                    .any(|h| same_site(&h, &page))
            })
            .collect();
        found.sort_by(|a, b| a.title.cmp(&b.title));
        for item in found {
            push(item, Reason::Website, &mut out);
        }
    }
    let names = [input.app_name.to_lowercase(), input.window_title.to_lowercase()];
    let mut titled: Vec<&Item> = live_logins(state)
        .filter(|item| {
            let title = item.title.to_lowercase();
            title.chars().count() >= 3
                && names
                    .iter()
                    .any(|n| !n.is_empty() && (n.contains(&title) || title.contains(n.as_str())))
        })
        .collect();
    titled.sort_by(|a, b| a.title.cmp(&b.title));
    for item in titled {
        push(item, Reason::Title, &mut out);
    }
    out
}

fn by_kind(state: &State, kind: &str) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = state
        .items()
        .filter(|i| i.trashed_ms.is_none())
        .filter(|item| {
            layout::spec(item).is_ok_and(|spec| {
                layout::ordered(item, spec)
                    .iter()
                    .any(|f| f.fill == Some(kind) && !f.field.value.expose().is_empty())
            })
        })
        .map(|item| Candidate {
            item: item.id.clone(),
            title: item.title.clone(),
            subtitle: String::new(),
            reason: Reason::Kind,
        })
        .collect();
    out.sort_by(|a, b| a.title.cmp(&b.title));
    out
}

fn methods(input: &Input, remembered: Option<&memory::AppMemory>) -> Vec<Method> {
    // Electron은 AX 값이 들어가도 앱 상태가 안 바뀌는 일이 많아 키 입력을 먼저 쓴다.
    let mut order = if is_terminal(input.app.trim()) {
        vec![Method::Terminal, Method::Paste]
    } else if input.electron {
        vec![Method::Keys, Method::Ax, Method::Paste]
    } else {
        vec![Method::Ax, Method::Keys, Method::Paste]
    };
    if let Some(memory) = remembered {
        for failed in &memory.failed {
            if let Some(at) = order.iter().position(|m| m == failed) {
                let method = order.remove(at);
                order.push(method);
            }
        }
        if let Some(method) = memory.method
            && let Some(at) = order.iter().position(|m| *m == method)
        {
            order.remove(at);
            order.insert(0, method);
        }
    }
    if input.secure_input {
        order.retain(|m| *m != Method::Keys);
    }
    order
}
