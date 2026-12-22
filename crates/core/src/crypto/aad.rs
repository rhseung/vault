use super::CryptoError;

// 숫자는 암호문의 AAD에 들어가 저장되므로 바꾸거나 다시 쓰지 않는다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum RecordKind {
    KeyBundle = 1,
    RecoverySlot = 2,
    ItemKey = 3,
    Item = 4,
    Attachment = 5,
    Device = 6,
    Approval = 7,
    ShareKey = 8,
    VaultInfo = 9,
    GrantCache = 10,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Context<'a> {
    pub vault: &'a str,
    pub record: &'a str,
    pub kind: RecordKind,
}

impl Context<'_> {
    // ID마다 길이를 앞에 붙여, 금고 "ab"와 레코드 "c"가 금고 "a"와 레코드 "bc"와 같은 바이트가 되지 않게 한다.
    pub(super) fn aad(&self, version: u8) -> Result<Vec<u8>, CryptoError> {
        let mut aad = Vec::with_capacity(6 + self.vault.len() + self.record.len());
        aad.push(version);
        aad.push(self.kind as u8);
        for id in [self.vault, self.record] {
            let len = u16::try_from(id.len()).map_err(|_| CryptoError::IdTooLong)?;
            aad.extend_from_slice(&len.to_be_bytes());
            aad.extend_from_slice(id.as_bytes());
        }
        Ok(aad)
    }
}

#[cfg(test)]
mod tests {
    use super::{Context, CryptoError, RecordKind};

    #[test]
    fn layout_is_version_kind_and_length_prefixed_ids() -> Result<(), CryptoError> {
        let aad = Context {
            vault: "v",
            record: "rec",
            kind: RecordKind::Item,
        }
        .aad(1)?;
        assert_eq!(aad, [1, 4, 0, 1, b'v', 0, 3, b'r', b'e', b'c']);
        Ok(())
    }

    #[test]
    fn rejects_ids_longer_than_u16() {
        let long = "x".repeat(usize::from(u16::MAX) + 1);
        let ctx = Context {
            vault: &long,
            record: "r",
            kind: RecordKind::Item,
        };
        assert_eq!(ctx.aad(1), Err(CryptoError::IdTooLong));
    }
}
