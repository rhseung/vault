use std::ops::Range;

use crate::registry::Address;

// 템플릿 안의 {{ vault://... }} 자리. 참조 바깥의 글자는 그대로 둔다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub span: Range<usize>,
    pub address: Address,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{text}` at byte {at} is not a vault:// reference")]
pub struct TemplateError {
    pub at: usize,
    pub text: String,
}

pub fn slots(template: &str) -> Result<Vec<Slot>, TemplateError> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(open) = template[from..].find("{{").map(|i| from + i) {
        let Some(close) = template[open..].find("}}").map(|i| open + i) else {
            break;
        };
        let inner = template[open + 2..close].trim();
        if inner.starts_with(Address::SCHEME) {
            let address = Address::parse(inner).map_err(|_| TemplateError {
                at: open,
                text: inner.to_owned(),
            })?;
            out.push(Slot {
                span: open..close + 2,
                address,
            });
        }
        from = close + 2;
    }
    Ok(out)
}

pub fn fill(template: &str, slots: &[Slot], values: &[&str]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut from = 0;
    for (slot, value) in slots.iter().zip(values) {
        out.push_str(&template[from..slot.span.start]);
        out.push_str(value);
        from = slot.span.end;
    }
    out.push_str(&template[from..]);
    out
}

pub fn is_reference(value: &str) -> bool {
    value.starts_with(Address::SCHEME)
}

#[cfg(test)]
mod tests {
    use super::{fill, slots};

    #[test]
    fn fills_only_reference_slots() {
        let template = "url={{ vault://dev/db/url }}\nname={{ name }}\nkey={{vault://dev/stripe}}";
        let found = slots(template).unwrap_or_default();
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].address.item, "stripe");
        assert_eq!(
            fill(template, &found, &["postgres://x", "sk"]),
            "url=postgres://x\nname={{ name }}\nkey=sk"
        );
    }

    #[test]
    fn rejects_broken_references() {
        assert!(slots("{{ vault://only }}").is_err());
    }
}
