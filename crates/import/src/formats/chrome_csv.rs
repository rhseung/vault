use vault_core::import::draft::Draft;

use crate::convert::Table;
use crate::{Format, ImportError, Parsed, Source};

pub static FORMAT: Format = Format {
    id: "chrome-csv",
    name: "Chrome, Arc, Edge, Brave (CSV)",
    guide: "Chrome: 설정 → 자동 완성 및 비밀번호 → Google 비밀번호 관리자 → 설정 → 비밀번호 내보내기. Arc와 Brave, Edge도 같은 메뉴에서 CSV로 내보낸다.",
    plaintext: true,
    detect,
    parse,
};

fn table(source: &Source<'_>) -> Option<Table> {
    Table::parse(source.text()?).filter(|t| t.has(&["name", "url", "username", "password"]))
}

fn detect(source: &Source<'_>) -> bool {
    table(source).is_some()
}

fn parse(source: &Source<'_>) -> Result<Parsed, ImportError> {
    let table = table(source).ok_or(ImportError::NotThisFormat("Chrome CSV"))?;
    let mut parsed = Parsed::default();
    for row in &table.rows {
        let url = table.get(row, "url");
        let name = table.get(row, "name");
        let mut draft = Draft::login(if name.is_empty() { url } else { name });
        draft.set("username", table.get(row, "username"));
        draft.set("password", table.get(row, "password"));
        draft.set("notes", table.get(row, "note"));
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
    fn reads_chrome_csv() {
        let text =
            "name,url,username,password,note\ngithub.com,https://github.com/login,octo,pw,\"a, note\"\n";
        let source = Source {
            name: "Chrome Passwords.csv",
            bytes: text.as_bytes(),
            password: None,
        };
        assert!((super::FORMAT.detect)(&source));
        let parsed = (super::FORMAT.parse)(&source).unwrap_or_default();
        assert_eq!(parsed.items.len(), 1);
        assert_eq!(parsed.items[0].title, "github.com");
        assert_eq!(
            parsed.items[0]
                .fields
                .get("notes")
                .map(vault_core::model::Secret::expose),
            Some("a, note")
        );
    }
}
