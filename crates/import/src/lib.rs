pub mod convert;

use vault_core::import::draft::Draft;

#[derive(Debug)]
pub struct Format {
    pub id: &'static str,
    pub name: &'static str,
    // 가져올 곳에서 파일을 내보내는 방법.
    pub guide: &'static str,
    // 평문 파일이면 가져온 뒤 지우라고 알린다.
    pub plaintext: bool,
    pub detect: fn(&Source<'_>) -> bool,
    pub parse: fn(&Source<'_>) -> Result<Parsed, ImportError>,
}

#[derive(Debug, Clone, Copy)]
pub struct Source<'a> {
    pub name: &'a str,
    pub bytes: &'a [u8],
    // 암호로 잠긴 내보내기 파일의 암호.
    pub password: Option<&'a str>,
}

impl Source<'_> {
    pub fn extension(&self) -> String {
        self.name
            .rsplit_once('.')
            .map_or_default(|(_, e)| e.to_ascii_lowercase())
    }

    pub fn text(&self) -> Option<&str> {
        let bytes = self.bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(self.bytes);
        std::str::from_utf8(bytes).ok()
    }
}

#[derive(Debug, Default)]
pub struct Parsed {
    pub items: Vec<Draft>,
    pub skipped: Vec<Skipped>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub title: String,
    pub reason: String,
}

// 오류에는 파일 내용을 넣지 않는다.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ImportError {
    #[error("this file is not a {0} export")]
    NotThisFormat(&'static str),
    #[error("{0}")]
    Malformed(String),
    #[error("this export is encrypted; {0}")]
    Encrypted(&'static str),
    #[error("this export is protected by a password")]
    NeedsPassword,
    #[error("the password does not open this export")]
    WrongPassword,
}

include!(concat!(env!("OUT_DIR"), "/formats.rs"));

pub fn detect(source: &Source<'_>) -> Option<&'static Format> {
    FORMATS.iter().copied().find(|format| (format.detect)(source))
}

pub fn format(id: &str) -> Option<&'static Format> {
    FORMATS.iter().copied().find(|format| format.id == id)
}

// 제목이 없는 로그인은 사이트 이름을 제목으로 쓴다.
pub fn host_title(url: &str) -> String {
    let host = vault_core::import::draft::host(url);
    if host.is_empty() { url.to_owned() } else { host }
}
