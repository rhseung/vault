pub mod password;

use vault_core::registry;

#[derive(Debug, Default, Clone)]
pub struct FieldHints<'a> {
    pub autocomplete: Option<&'a str>,
    pub label: Option<&'a str>,
    pub name: Option<&'a str>,
    pub placeholder: Option<&'a str>,
}

pub fn classify(hints: &FieldHints<'_>) -> Option<&'static str> {
    let kinds = registry::fill_kinds();
    if let Some(token) = hints.autocomplete.and_then(|a| a.split_whitespace().last())
        && let Some(kind) = kinds.iter().find(|k| k.id.eq_ignore_ascii_case(token))
    {
        return Some(kind.id);
    }
    let texts: Vec<String> = [hints.label, hints.name, hints.placeholder]
        .into_iter()
        .flatten()
        .map(str::to_lowercase)
        .collect();
    kinds
        .iter()
        .flat_map(|kind| {
            kind.ko
                .iter()
                .chain(kind.en)
                .map(move |word| (kind.id, word.to_lowercase()))
        })
        .filter(|(_, word)| texts.iter().any(|text| text.contains(word.as_str())))
        .max_by_key(|(_, word)| word.chars().count())
        .map(|(id, _)| id)
}

#[cfg(test)]
mod tests {
    use super::{FieldHints, classify};

    #[test]
    fn prefers_the_autocomplete_token() {
        let hints = FieldHints {
            autocomplete: Some("section-login current-password"),
            ..FieldHints::default()
        };
        assert_eq!(classify(&hints), Some("current-password"));
    }

    #[test]
    fn falls_back_to_the_longest_keyword() {
        let hints = FieldHints {
            label: Some("새 비밀번호"),
            ..FieldHints::default()
        };
        assert_eq!(classify(&hints), Some("new-password"));
    }
}
