#[derive(Debug)]
pub struct Format {
    pub id: &'static str,
    pub name: &'static str,
    pub detect: fn(&[u8]) -> bool,
}

include!(concat!(env!("OUT_DIR"), "/formats.rs"));

pub fn detect(bytes: &[u8]) -> Option<&'static Format> {
    FORMATS.iter().copied().find(|format| (format.detect)(bytes))
}
