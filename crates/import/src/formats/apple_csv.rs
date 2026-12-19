use vault_core::import::draft::Draft;

use crate::convert::Table;
use crate::{Format, ImportError, Parsed, Source};

pub static FORMAT: Format = Format {
    id: "apple-csv",
    name: "Apple Passwords, Safari (CSV)",
    guide: "Mac 암호 앱 → 파일 → 모든 암호를 파일로 내보내기. Safari는 파일 → 내보내기 → 암호. 패스키는 CSV에 들어가지 않으니 iPhone 암호 앱의 다른 앱으로 내보내기(CXP)를 쓴다.",
    plaintext: true,
    detect,
    parse,
};

fn table(source: &Source<'_>) -> Option<Table> {
    Table::parse(source.text()?).filter(|t| t.has(&["title", "url", "username", "password"]))
}

fn detect(source: &Source<'_>) -> bool {
    table(source).is_some()
}

fn parse(source: &Source<'_>) -> Result<Parsed, ImportError> {
    let table = table(source).ok_or(ImportError::NotThisFormat("Apple Passwords CSV"))?;
    let mut parsed = Parsed::default();
    for row in &table.rows {
        let url = table.get(row, "url");
        let title = table.get(row, "title");
        let mut draft = Draft::login(if title.is_empty() { url } else { title });
        draft.set("username", table.get(row, "username"));
        draft.set("password", table.get(row, "password"));
        draft.set("notes", table.get(row, "notes"));
        draft.set("otp", table.get(row, "otpauth"));
        if !url.is_empty() {
            draft.urls.push(url.to_owned());
        }
        parsed.items.push(draft);
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use crate::Source;

    #[test]
    fn reads_apple_passwords_csv() {
        let text = "Title,URL,Username,Password,Notes,OTPAuth\nGitHub,https://github.com,octo,pw,,otpauth://totp/GitHub?secret=JBSWY3DPEHPK3PXP\n";
        let source = Source {
            name: "Passwords.csv",
            bytes: text.as_bytes(),
            password: None,
        };
        assert!((super::FORMAT.detect)(&source));
        assert!(!(crate::formats::chrome_csv::FORMAT.detect)(&source));
        let parsed = (super::FORMAT.parse)(&source).unwrap_or_default();
        assert!(
            parsed.items[0]
                .fields
                .get("otp")
                .is_some_and(|v| v.expose().starts_with("otpauth://"))
        );
    }
}
