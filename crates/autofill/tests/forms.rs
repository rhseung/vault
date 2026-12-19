// 폼 스냅숏 회귀 테스트. 피드백 하나 = 스냅숏 파일 하나라 파일을 읽어 돌린다(테스트만의 IO).
#![allow(clippy::disallowed_methods)]

use std::fs;
use std::path::PathBuf;

use serde::Deserialize;
use vault_autofill::{FieldHints, analyze};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    host: Option<String>,
    fields: Vec<Field>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Field {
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
    expect: Option<String>,
    #[serde(default)]
    keypad: bool,
}

impl Field {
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
}

#[test]
fn every_form_snapshot_classifies_as_expected() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/forms");
    let mut paths: Vec<PathBuf> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    paths.sort();
    assert_ne!(paths.len(), 0);
    let mut failures = Vec::new();
    for path in &paths {
        let name = path
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        let snapshot: Snapshot = match fs::read_to_string(path).map(|t| serde_json::from_str(&t)) {
            Ok(Ok(s)) => s,
            other => {
                failures.push(format!("{name}: unreadable ({:?})", other.err()));
                continue;
            }
        };
        let hints: Vec<FieldHints<'_>> = snapshot.fields.iter().map(Field::hints).collect();
        let analysis = analyze(snapshot.host.as_deref(), &hints, &[]);
        for (i, field) in snapshot.fields.iter().enumerate() {
            let got = analysis.guesses[i].map(|g| g.kind);
            if got != field.expect.as_deref() || analysis.keypad[i] != field.keypad {
                failures.push(format!(
                    "{name} field {i}: expected {:?} keypad={}, got {got:?} keypad={} via {:?}",
                    field.expect,
                    field.keypad,
                    analysis.keypad[i],
                    analysis.explain(i)
                ));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
