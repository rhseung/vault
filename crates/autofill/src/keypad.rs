use crate::classify::{FieldHints, is_password};
use crate::text;

// 은행·카드사 보안 모듈(TransKey, nProtect, K-Defense, TouchEn 등)은 입력란을 읽기 전용으로 두고 화면 키패드로만 받는다. 값을 넣어도 모듈이 버리므로 채우지 않고 보기 전용으로 띄운다.
const MARKERS: [&str; 7] = [
    "transkey",
    "nppfs",
    "npkencrypt",
    "kdefense",
    "touchen",
    "keypad",
    "raonk",
];

#[must_use]
pub fn virtual_keypad(hints: &FieldHints<'_>) -> bool {
    let marked = [hints.class_name, hints.name, hints.id]
        .into_iter()
        .flatten()
        .map(text::compact)
        .any(|t| MARKERS.iter().any(|m| t.contains(m)));
    marked || (hints.read_only && is_password(hints))
}

#[cfg(test)]
mod tests {
    use super::virtual_keypad;
    use crate::classify::FieldHints;

    #[test]
    fn spots_security_module_markers() {
        let transkey = FieldHints {
            class_name: Some("inp_txt transkey_input"),
            ..FieldHints::default()
        };
        assert!(virtual_keypad(&transkey));
        let read_only = FieldHints {
            input_type: Some("password"),
            read_only: true,
            ..FieldHints::default()
        };
        assert!(virtual_keypad(&read_only));
    }

    #[test]
    fn plain_fields_are_typed() {
        let password = FieldHints {
            input_type: Some("password"),
            name: Some("pw"),
            ..FieldHints::default()
        };
        assert!(!virtual_keypad(&password));
        let read_only_text = FieldHints {
            input_type: Some("text"),
            read_only: true,
            ..FieldHints::default()
        };
        assert!(!virtual_keypad(&read_only_text));
    }
}
