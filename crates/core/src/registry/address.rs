use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub vault: String,
    pub item: String,
    pub field: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AddressError {
    #[error("an address starts with vault://")]
    Scheme,
    #[error("an address is vault://<vault>/<item>[/<field>]")]
    Shape,
}

impl Address {
    pub const SCHEME: &'static str = "vault://";

    pub fn parse(text: &str) -> Result<Self, AddressError> {
        let rest = text.strip_prefix(Self::SCHEME).ok_or(AddressError::Scheme)?;
        let parts: Vec<&str> = rest.split('/').collect();
        if parts.iter().any(|p| p.is_empty()) {
            return Err(AddressError::Shape);
        }
        match parts.as_slice() {
            [vault, item] => Ok(Self {
                vault: (*vault).into(),
                item: (*item).into(),
                field: None,
            }),
            [vault, item, field] => Ok(Self {
                vault: (*vault).into(),
                item: (*item).into(),
                field: Some((*field).into()),
            }),
            _ => Err(AddressError::Shape),
        }
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}/{}", Self::SCHEME, self.vault, self.item)?;
        if let Some(field) = &self.field {
            write!(f, "/{field}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Address, AddressError};

    #[test]
    fn round_trips() {
        for text in ["vault://personal/github", "vault://personal/github/password"] {
            assert_eq!(Address::parse(text).map(|a| a.to_string()).as_deref(), Ok(text));
        }
    }

    #[test]
    fn rejects_bad_shapes() {
        assert_eq!(Address::parse("op://a/b"), Err(AddressError::Scheme));
        assert_eq!(Address::parse("vault://a"), Err(AddressError::Shape));
        assert_eq!(Address::parse("vault://a//c"), Err(AddressError::Shape));
        assert_eq!(Address::parse("vault://a/b/c/d"), Err(AddressError::Shape));
    }
}
