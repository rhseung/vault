use serde::Deserialize;
use serde_json::{Value, json};
use vault_autofill::matching::{self, Confidence, ItemField};
use vault_autofill::urls::{self, UrlMatch};
use vault_autofill::{Analysis, Choice, FieldHints, Fill, Learned, Slot, analyze, choose, parts};
use vault_core::autofill::rule::{self, SiteRule, Target};
use vault_core::crypto::Totp;
use vault_core::items::{fill, layout, list};
use vault_core::model::{Item, ItemId, Script};
use vault_core::registry::{Caller, FieldKind};
use vault_core::wire::{ErrorCode, Response};

use crate::approvals::Pending;
use crate::{Daemon, error, locked};

const CONFIRMED_TYPES: &[&str] = &[
    "card",
    "identity",
    "bank-account",
    "passport",
    "drivers-license",
    "resident-card",
];

#[derive(Debug, Deserialize)]
struct PageOption {
    value: String,
    text: String,
}

// 확장이 보내는 입력란 모양. 폼 스냅숏(crates/autofill/tests/forms)과 같은 이름을 쓴다.
#[derive(Debug, Default, Deserialize)]
struct PageField {
    autocomplete: Option<String>,
    #[serde(rename = "type")]
    input_type: Option<String>,
    name: Option<String>,
    id: Option<String>,
    label: Option<String>,
    aria_label: Option<String>,
    placeholder: Option<String>,
    maxlength: Option<u32>,
    class: Option<String>,
    #[serde(default)]
    readonly: bool,
    #[serde(default)]
    options: Vec<PageOption>,
}

impl PageField {
    fn hints(&self) -> FieldHints<'_> {
        FieldHints {
            autocomplete: self.autocomplete.as_deref(),
            input_type: self.input_type.as_deref(),
            name: self.name.as_deref(),
            id: self.id.as_deref(),
            label: self.label.as_deref(),
            aria_label: self.aria_label.as_deref(),
            placeholder: self.placeholder.as_deref(),
            max_length: self.maxlength,
            class_name: self.class.as_deref(),
            read_only: self.readonly,
        }
    }

    fn choices(&self) -> Vec<Choice<'_>> {
        self.options
            .iter()
            .map(|o| Choice {
                value: &o.value,
                text: &o.text,
            })
            .collect()
    }

    fn token(&self) -> Option<&str> {
        self.autocomplete.as_deref()?.split_whitespace().last()
    }
}

#[derive(Debug, Deserialize)]
struct CandidatesInput {
    page: String,
    fields: Vec<PageField>,
}

#[derive(Debug, Deserialize)]
struct Chosen {
    index: usize,
    field: String,
}

#[derive(Debug, Deserialize)]
struct FillInput {
    page: String,
    item: ItemId,
    fields: Vec<PageField>,
    // 사용자가 메뉴를 연 폼의 칸들. 비우면 모든 칸.
    #[serde(default)]
    only: Option<Vec<usize>>,
    // "혹시 이것?"에서 고른 필드를 이 칸 하나에만 넣는다.
    #[serde(default)]
    chosen: Option<Chosen>,
}

struct Shape<'a> {
    item: &'a Item,
    fields: Vec<layout::Resolved<'a>>,
    urls: Vec<(&'a str, UrlMatch)>,
}

fn shape(item: &Item) -> Option<Shape<'_>> {
    let spec = layout::spec(item).ok()?;
    let fields = layout::ordered(item, spec);
    let urls = vault_core::autofill::site::website_matches(item);
    Some(Shape { item, fields, urls })
}

// 로그인 폼의 이메일 칸에는 아이디가 이메일인 경우가 많아 아이디 필드를 같이 본다.
fn same_kind(page: &str, field: &str) -> bool {
    page == field || (page == "email" && field == "username")
}

fn kind_at(analysis: &Analysis<'_>, i: usize) -> Option<&'static str> {
    analysis.guesses.get(i).copied().flatten().map(|g| g.kind)
}

impl Shape<'_> {
    fn item_fields(&self) -> Vec<ItemField<'_>> {
        self.fields
            .iter()
            .filter(|f| !f.field.value.expose().is_empty())
            .map(|f| ItemField {
                id: f.id,
                fill: f.fill,
                label: &f.label,
            })
            .collect()
    }

    fn pick(&self, kind: Option<&str>, label: Option<&str>) -> Option<(&str, Confidence)> {
        let fields = self.item_fields();
        if let Some(kind) = kind
            && let Some(f) = fields
                .iter()
                .find(|f| f.fill.is_some_and(|fill| same_kind(kind, fill)))
        {
            return Some((f.id, Confidence::Exact));
        }
        matching::candidates(kind, label, &fields)
            .first()
            .map(|c| (c.field, c.confidence))
    }

    fn on_page(&self, page: &str) -> Option<urls::Strength> {
        self.urls
            .iter()
            .filter_map(|(url, mode)| urls::strength(url, *mode, page))
            .max()
    }

    // 사이트 규칙이 이 항목의 필드를 가리키면 그것이 분류보다 앞선다.
    fn field_for(&self, analysis: &Analysis<'_>, page: &[PageField], i: usize) -> Option<(&str, Confidence)> {
        match analysis.learned.get(i).and_then(Option::as_ref) {
            Some(Learned::Never) => return None,
            Some(Learned::Field(SiteRule {
                target: Target::Field { item, field },
                ..
            })) => {
                return self
                    .fields
                    .iter()
                    .find(|f| item == &self.item.id && f.id == field)
                    .map(|f| (f.id, Confidence::Exact));
            }
            _ => {}
        }
        if analysis.keypad.get(i).copied().unwrap_or(false) {
            return None;
        }
        self.pick(kind_at(analysis, i), page.get(i)?.label.as_deref())
    }
}

impl Daemon {
    pub(crate) fn fill_control(
        &mut self,
        op: &str,
        input: Value,
        caller: &Caller,
        now_ms: u64,
        seed: [u8; 16],
    ) -> Option<Response> {
        if !matches!(op, "fill-candidates" | "fill") {
            return None;
        }
        // 에이전트는 값을 보지 않는다. 폼 채우기는 확장과 앱을 거친 사람의 요청만 받는다.
        if matches!(caller, Caller::Agent { .. }) {
            return Some(error(ErrorCode::Denied, "only people fill forms"));
        }
        if self.is_unlocked() && now_ms.saturating_sub(self.last_used_ms) > self.idle_lock_ms {
            self.lock();
        }
        if !self.is_unlocked() {
            return Some(locked());
        }
        self.last_used_ms = now_ms;
        Some(if op == "fill-candidates" {
            match serde_json::from_value(input) {
                Ok(input) => Response::Ok(self.candidates(&input)),
                Err(e) => error(ErrorCode::Input, &e.to_string()),
            }
        } else {
            match serde_json::from_value::<FillInput>(input.clone()) {
                // 넣을 값이 없으면 묻지 않는다(인증번호 칸인데 코드가 없는 항목 등).
                Ok(parsed) => match self.needs_confirmation(&parsed) {
                    Some(title) if has_values(&self.fill(&parsed, now_ms)) => {
                        self.ask_fill(input, &parsed, &title, now_ms, seed)
                    }
                    _ => self.fill(&parsed, now_ms),
                },
                Err(e) => error(ErrorCode::Input, &e.to_string()),
            }
        })
    }

    fn shapes(&self) -> Vec<Shape<'_>> {
        self.state
            .items()
            .filter(|item| item.in_use() && !item.draft)
            .filter_map(shape)
            .collect()
    }

    fn candidates(&self, input: &CandidatesInput) -> Value {
        let rules = rule::all(&self.state);
        let hints: Vec<FieldHints<'_>> = input.fields.iter().map(PageField::hints).collect();
        let analysis = analyze(Some(&input.page), &hints, &rules);
        let shapes = self.shapes();
        let lookalike = urls::lookalike(
            &input.page,
            shapes.iter().flat_map(|s| s.urls.iter().map(|(url, _)| *url)),
        );
        let plan: Vec<Value> = (0..input.fields.len())
            .map(|i| {
                json!({
                    "kind": kind_at(&analysis, i),
                    "keypad": analysis.keypad.get(i).copied().unwrap_or(false),
                    "never": matches!(analysis.learned.get(i).and_then(Option::as_ref), Some(Learned::Never)),
                    "signature": input.fields.get(i).and_then(|f| vault_autofill::signature(&f.hints())),
                })
            })
            .collect();
        let mut found: Vec<(bool, Option<urls::Strength>, u64, Value)> = shapes
            .iter()
            .filter_map(|s| {
                let strength = s.on_page(&input.page);
                // 주소가 있는 항목은 그 사이트에서만 낸다. 닮은 도메인에서는 아무 로그인도 내지 않는다.
                if !s.urls.is_empty() && (strength.is_none() || lookalike.is_some()) {
                    return None;
                }
                let picks: Vec<(usize, &str, bool)> = (0..input.fields.len())
                    .filter_map(|i| {
                        let (field, confidence) = s.field_for(&analysis, &input.fields, i)?;
                        Some((i, field, confidence == Confidence::Exact))
                    })
                    .collect();
                if picks.is_empty() {
                    return None;
                }
                let sure = picks.iter().any(|p| p.2);
                let fields: Vec<Value> = picks
                    .iter()
                    .map(|(i, field, sure)| json!({ "index": i, "field": field, "sure": sure }))
                    .collect();
                Some((
                    sure,
                    strength,
                    s.item.updated_ms,
                    json!({
                        "id": s.item.id.0,
                        "type": s.item.item_type,
                        "title": s.item.title,
                        "subtitle": list::subtitle(s.item),
                        "sure": sure,
                        "fields": fields,
                    }),
                ))
            })
            .collect();
        found.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(b.2.cmp(&a.2)));
        json!({
            "fields": plan,
            "items": found.into_iter().map(|f| f.3).collect::<Vec<_>>(),
            "lookalike": lookalike.map(|l| l.imitates),
        })
    }

    // 카드와 신분 정보, "볼 때 다시 확인"을 켠 칸은 페이지에 넣기 전에 맥 앱에서 확인받는다.
    fn needs_confirmation(&self, input: &FillInput) -> Option<String> {
        let item = self.state.item(&input.item)?;
        let sensitive = CONFIRMED_TYPES.contains(&item.item_type.as_str());
        let reauth = item
            .fields
            .values()
            .any(|f| f.reauth && !f.value.expose().is_empty());
        (sensitive || reauth).then(|| item.title.clone())
    }

    fn ask_fill(
        &mut self,
        raw: Value,
        input: &FillInput,
        title: &str,
        now_ms: u64,
        seed: [u8; 16],
    ) -> Response {
        let mut summary = serde_json::Map::new();
        summary.insert("op".into(), json!("daemon.fill"));
        summary.insert("item".into(), json!(input.item.0));
        summary.insert("title".into(), json!(title));
        let site = vault_core::import::draft::host(&input.page);
        if !site.is_empty() {
            summary.insert("site".into(), json!(site));
        }
        let id = self.ask(
            &Caller::Human,
            Pending::Fill { input: raw },
            summary,
            now_ms,
            seed,
        );
        Response::NeedsApproval {
            op: "daemon.fill".into(),
            message: "confirm the fill in Vault".into(),
            id: Some(id),
        }
    }

    pub(crate) fn confirmed_fill(&self, input: Value, now_ms: u64) -> Value {
        match serde_json::from_value::<FillInput>(input).map(|input| self.fill(&input, now_ms)) {
            Ok(Response::Ok(out)) => out,
            Ok(Response::Error { message, .. }) => json!({ "error": message }),
            Ok(_) => json!({ "error": "the fill did not finish" }),
            Err(e) => json!({ "error": e.to_string() }),
        }
    }

    fn fill(&self, input: &FillInput, now_ms: u64) -> Response {
        let Some(s) = self
            .state
            .item(&input.item)
            .filter(|i| i.in_use())
            .and_then(shape)
        else {
            return error(ErrorCode::NotFound, &format!("no item `{}`", input.item.0));
        };
        if !s.urls.is_empty() {
            let saved = s.urls.iter().map(|(url, _)| *url);
            if s.on_page(&input.page).is_none() || urls::lookalike(&input.page, saved).is_some() {
                return error(ErrorCode::Denied, "this item is not saved for this site");
            }
        }
        let rules = rule::all(&self.state);
        let hints: Vec<FieldHints<'_>> = input.fields.iter().map(PageField::hints).collect();
        let analysis = analyze(Some(&input.page), &hints, &rules);
        let value_of = |id: &str, i: usize| -> Option<String> {
            let field = s.fields.iter().find(|f| f.id == id)?;
            let raw = field.field.value.expose();
            if field.kind == FieldKind::Totp {
                let code = Totp::parse(raw).ok()?.window(now_ms / 1000).current;
                return Some(code.expose().to_owned());
            }
            let kind = kind_at(&analysis, i);
            let script = if kind.is_some_and(|k| k.ends_with("-latin")) {
                Script::Latin
            } else {
                Script::Hangul
            };
            let token = input.fields.get(i)?.token().or(kind).unwrap_or_default();
            fill::value(field.kind, raw, token, script)
        };

        if let Some(chosen) = &input.chosen {
            let values: Vec<Value> = value_of(&chosen.field, chosen.index)
                .map(|text| {
                    entry(
                        chosen.index,
                        &chosen.field,
                        &input.fields,
                        kind_at(&analysis, chosen.index),
                        &text,
                    )
                })
                .into_iter()
                .collect();
            return Response::Ok(json!({ "id": s.item.id.0, "values": values }));
        }

        let wanted = |i: usize| input.only.as_ref().is_none_or(|only| only.contains(&i));
        let mut out: Vec<Value> = Vec::new();
        let mut done = vec![false; input.fields.len()];
        split_groups(
            &s,
            &analysis,
            &input.fields,
            &value_of,
            &wanted,
            &mut done,
            &mut out,
        );
        for (i, already) in done.iter().enumerate() {
            if *already || !wanted(i) {
                continue;
            }
            // 확실한 칸만 한 번에 채운다. 라벨로 짐작한 칸은 메뉴에서 골라야 넣는다.
            let Some((id, Confidence::Exact)) = s.field_for(&analysis, &input.fields, i) else {
                continue;
            };
            if let Some(text) = value_of(id, i) {
                out.push(entry(i, id, &input.fields, kind_at(&analysis, i), &text));
            }
        }
        Response::Ok(json!({ "id": s.item.id.0, "values": out }))
    }
}

// 드롭다운에는 글자 대신 고를 항목 번호를 돌려준다.
fn entry(i: usize, field: &str, page: &[PageField], kind: Option<&str>, text: &str) -> Value {
    let options = page.get(i).map_or_default(PageField::choices);
    if options.is_empty() {
        return json!({ "index": i, "field": field, "text": text });
    }
    match choose(kind.unwrap_or_default(), text, &options) {
        Some(pick) => json!({ "index": i, "field": field, "pick": pick }),
        None => json!({ "index": i, "field": field, "text": text }),
    }
}

// 한국식으로 나뉜 칸(휴대폰 3칸, 카드 4칸 등)은 값 하나를 쪼개 넣는다.
fn split_groups(
    s: &Shape<'_>,
    analysis: &Analysis<'_>,
    page: &[PageField],
    value_of: &dyn Fn(&str, usize) -> Option<String>,
    wanted: &dyn Fn(usize) -> bool,
    done: &mut [bool],
    out: &mut Vec<Value>,
) {
    for group in &analysis.groups {
        let Some(&first) = group.fields.first() else {
            continue;
        };
        if !group.fields.iter().any(|&i| wanted(i)) {
            continue;
        }
        let Some((id, Confidence::Exact)) = s.field_for(analysis, page, first) else {
            continue;
        };
        let Some(whole) = value_of(id, first) else {
            continue;
        };
        let choices: Vec<Vec<Choice<'_>>> = group
            .fields
            .iter()
            .map(|&i| page.get(i).map_or_default(PageField::choices))
            .collect();
        let slots: Vec<Slot<'_>> = group
            .fields
            .iter()
            .zip(&choices)
            .map(|(&i, options)| Slot {
                max_length: page.get(i).and_then(|f| f.maxlength),
                options,
            })
            .collect();
        let Some(fills) = parts(group.kind, &whole, &slots) else {
            continue;
        };
        for (&i, part) in group.fields.iter().zip(fills) {
            if let Some(slot) = done.get_mut(i) {
                *slot = true;
            }
            match part {
                Fill::Text(text) => out.push(json!({ "index": i, "field": id, "text": text })),
                Fill::Pick(option) => out.push(json!({ "index": i, "field": id, "pick": option })),
                Fill::Skip => {}
            }
        }
    }
}

fn has_values(response: &Response) -> bool {
    match response {
        Response::Ok(out) => out["values"].as_array().is_some_and(|v| !v.is_empty()),
        _ => false,
    }
}
