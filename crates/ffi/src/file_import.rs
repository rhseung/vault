use serde_json::json;
use vault_import::{ImportError, Source};
use zeroize::Zeroizing;

use crate::cxp::CxfSkipped;

#[derive(Debug, Clone, uniffi::Record)]
pub struct ImportFormatInfo {
    pub id: String,
    pub name: String,
    pub guide: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FileImport {
    /// Set when nothing could be read. Swift matches on this instead of on error variants.
    pub problem: Option<FileImportProblem>,
    pub format: String,
    /// Input for the `import.preview` and `import.apply` ops: `{"items": [...]}`.
    pub input_json: String,
    pub skipped: Vec<CxfSkipped>,
    /// The file held secrets in plain text, so the app should offer to delete it.
    pub plaintext: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FileImportProblem {
    Unknown,
    NeedsPassword,
    WrongPassword,
    Unreadable,
}

impl From<ImportError> for FileImportProblem {
    fn from(error: ImportError) -> Self {
        match error {
            ImportError::NeedsPassword => Self::NeedsPassword,
            ImportError::WrongPassword => Self::WrongPassword,
            _ => Self::Unreadable,
        }
    }
}

impl FileImport {
    fn failed(problem: FileImportProblem) -> Self {
        Self {
            problem: Some(problem),
            format: String::new(),
            input_json: String::new(),
            skipped: Vec::new(),
            plaintext: false,
        }
    }
}

#[uniffi::export]
#[must_use]
pub fn import_formats() -> Vec<ImportFormatInfo> {
    vault_import::FORMATS
        .iter()
        .map(|format| ImportFormatInfo {
            id: format.id.to_owned(),
            name: format.name.to_owned(),
            guide: format.guide.to_owned(),
        })
        .collect()
}

/// Reads another password manager's export file into import drafts. `format` overrides detection.
// UniFFI는 Option<&str>을 받지 못한다.
#[allow(clippy::needless_pass_by_value)]
#[uniffi::export]
pub fn file_import_input(
    name: &str,
    bytes: Vec<u8>,
    password: Option<String>,
    format: Option<String>,
) -> FileImport {
    let bytes = Zeroizing::new(bytes);
    let password = password.map(Zeroizing::new);
    let source = Source {
        name,
        bytes: &bytes,
        password: password.as_deref().map(String::as_str),
    };
    let format = match format.as_deref() {
        Some(id) => vault_import::format(id),
        None => vault_import::detect(&source),
    };
    let Some(format) = format else {
        return FileImport::failed(FileImportProblem::Unknown);
    };
    let parsed = match (format.parse)(&source) {
        Ok(parsed) => parsed,
        Err(error) => return FileImport::failed(error.into()),
    };
    let Ok(input) = serde_json::to_string(&json!({ "items": parsed.items })) else {
        return FileImport::failed(FileImportProblem::Unreadable);
    };
    FileImport {
        problem: None,
        format: format.id.to_owned(),
        input_json: input,
        skipped: parsed
            .skipped
            .into_iter()
            .map(|s| CxfSkipped {
                title: s.title,
                reason: s.reason,
            })
            .collect(),
        plaintext: format.plaintext,
    }
}

#[cfg(test)]
mod tests {
    use super::{FileImportProblem, file_import_input, import_formats};

    #[test]
    fn reads_a_browser_csv_and_names_its_format() {
        let csv = "name,url,username,password,note\nExample,https://example.com/login,alice,fake-pass-1,\n";
        let imported = file_import_input("Chrome Passwords.csv", csv.as_bytes().to_vec(), None, None);
        assert_eq!(imported.problem, None);
        assert_eq!(imported.format, "chrome-csv");
        assert!(imported.plaintext);
        assert!(imported.input_json.contains("example.com"));
    }

    #[test]
    fn unknown_files_are_refused_without_their_contents() {
        let refused = file_import_input("notes.txt", b"fake-secret-value".to_vec(), None, None);
        assert_eq!(refused.problem, Some(FileImportProblem::Unknown));
        assert_eq!(refused.input_json, "");
        assert!(import_formats().iter().any(|f| f.id == "1pux"));
    }
}
