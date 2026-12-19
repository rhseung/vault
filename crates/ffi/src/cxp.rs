use serde_json::{Value, json};
use vault_core::import::cxf::{self, SkippedItem};

use crate::{Core, CoreError};

#[derive(Debug, Clone, uniffi::Record)]
pub struct CxfSkipped {
    pub title: String,
    pub reason: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CxfImport {
    /// Input for the `import.preview` and `import.apply` ops: `{"items": [...]}`.
    pub input_json: String,
    pub skipped: Vec<CxfSkipped>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CxfExport {
    /// One CXF `Account`, to decode as `ASImportableAccount` with seconds-since-1970 dates.
    pub account_json: String,
    pub skipped: Vec<CxfSkipped>,
}

fn skipped(list: Vec<SkippedItem>) -> Vec<CxfSkipped> {
    list.into_iter()
        .map(|s| CxfSkipped {
            title: s.title,
            reason: s.reason,
        })
        .collect()
}

/// Turns the CXF accounts another app sent over CXP into import drafts.
///
/// # Errors
/// The JSON is not a list of CXF accounts.
#[uniffi::export]
pub fn cxf_import_input(accounts_json: &str) -> Result<CxfImport, CoreError> {
    let accounts: Vec<Value> = serde_json::from_str(accounts_json).map_err(|_| CoreError::InputJson)?;
    let (items, rest) = cxf::drafts(&accounts);
    let input = serde_json::to_string(&json!({ "items": items })).map_err(|_| CoreError::InputJson)?;
    Ok(CxfImport {
        input_json: input,
        skipped: skipped(rest),
    })
}

#[uniffi::export]
impl Core {
    /// Every item outside the trash as one CXF account, passkeys included, for `ASCredentialExportManager`.
    ///
    /// # Errors
    /// A lock was poisoned.
    pub fn cxf_account(
        &self,
        account_id: &str,
        user_name: &str,
        email: &str,
    ) -> Result<CxfExport, CoreError> {
        let state = self.state.lock().map_err(|_| CoreError::Poisoned)?;
        let (account, rest) = cxf::account(&state, account_id, user_name, email);
        let json = serde_json::to_string(&account).map_err(|_| CoreError::InputJson)?;
        Ok(CxfExport {
            account_json: json,
            skipped: skipped(rest),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::cxf_import_input;
    use crate::{CallerInfo, Core, CoreError, EnvInfo};

    #[test]
    fn an_exported_account_imports_back() -> Result<(), CoreError> {
        let core = Core::new();
        let env = EnvInfo {
            now_ms: 1,
            device: "mac".into(),
            seed: vec![0; 16],
            caller: CallerInfo::Human,
            approved: false,
        };
        core.run(
            "item.create".into(),
            r#"{"type":"login","title":"GitHub","fields":{"username":"octo","password":"pw"}}"#,
            env,
        )?;
        let exported = core.cxf_account("acct", "me", "me@example.test")?;
        let imported = cxf_import_input(&format!("[{}]", exported.account_json))?;
        assert!(imported.input_json.contains("GitHub"));
        assert!(imported.skipped.is_empty());
        Ok(())
    }
}
