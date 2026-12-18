use vault_core::import::draft::Draft;

use crate::convert::Table;
use crate::{Format, ImportError, Parsed, Source};

pub static FORMAT: Format = Format {
    id: "firefox-csv",
    name: "Firefox (CSV)",
    guide: "Firefox: 설정 → 개인 정보 및 보안 → 저장된 로그인 → ⋯ → 로그인 내보내기.",
    plaintext: true,
    detect,
    parse,
};

fn table(source: &Source<'_>) -> Option<Table> {
    Table::parse(source.text()?).filter(|t| t.has(&["url", "username", "password", "guid"]))
}

fn detect(source: &Source<'_>) -> bool {
    table(source).is_some()
}

fn parse(source: &Source<'_>) -> Result<Parsed, ImportError> {
    let table = table(source).ok_or(ImportError::NotThisFormat("Firefox CSV"))?;
    let mut parsed = Parsed::default();
    for row in &table.rows {
        let url = table.get(row, "url");
        let mut draft = Draft::login(&crate::host_title(url));
        draft.set("username", table.get(row, "username"));
        draft.set("password", table.get(row, "password"));
        draft.modified_ms = table.get(row, "timepasswordchanged").parse().ok();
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
    fn reads_firefox_csv() {
        let text = "\"url\",\"username\",\"password\",\"httpRealm\",\"formActionOrigin\",\"guid\",\"timeCreated\",\"timeLastUsed\",\"timePasswordChanged\"\n\"https://www.example.test\",\"me\",\"pw\",,\"\",\"{1}\",\"1\",\"2\",\"1700000000000\"\n";
        let source = Source {
            name: "logins.csv",
            bytes: text.as_bytes(),
            password: None,
        };
        assert!((super::FORMAT.detect)(&source));
        let parsed = (super::FORMAT.parse)(&source).unwrap_or_default();
        assert_eq!(parsed.items[0].title, "example.test");
        assert_eq!(parsed.items[0].modified_ms, Some(1_700_000_000_000));
    }
}
