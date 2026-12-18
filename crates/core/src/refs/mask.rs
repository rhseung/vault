use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use std::fmt::Write as _;

use zeroize::Zeroizing;

pub const MASK: &str = "<concealed by vault>";

// 이보다 짧은 값은 가리지 않는다. "1"이나 "true" 같은 값을 가리면 출력 전체가 망가진다.
const MIN_LEN: usize = 4;

// 값 그 자체와, 도구가 흔히 바꿔 찍는 꼴(base64, URL 인코딩, 16진수)을 함께 가린다.
#[derive(Default)]
pub struct Masker {
    needles: Vec<Zeroizing<String>>,
}

impl std::fmt::Debug for Masker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Masker")
            .field("needles", &self.needles.len())
            .finish()
    }
}

impl Masker {
    pub fn new<'a>(secrets: impl IntoIterator<Item = &'a str>) -> Self {
        let mut needles = Vec::new();
        for secret in secrets.into_iter().filter(|s| s.len() >= MIN_LEN) {
            let bytes = secret.as_bytes();
            needles.push(Zeroizing::new(secret.to_owned()));
            for engine in [&STANDARD, &STANDARD_NO_PAD, &URL_SAFE, &URL_SAFE_NO_PAD] {
                needles.push(Zeroizing::new(engine.encode(bytes)));
            }
            needles.push(Zeroizing::new(data_encoding::HEXLOWER.encode(bytes)));
            needles.push(Zeroizing::new(percent(secret)));
        }
        // 긴 것부터 바꿔야 base64 꼴 안의 짧은 값이 먼저 바뀌어 긴 꼴을 놓치지 않는다.
        needles.sort_by_key(|n| std::cmp::Reverse(n.len()));
        needles.dedup();
        Self { needles }
    }

    pub fn is_empty(&self) -> bool {
        self.needles.is_empty()
    }

    pub fn mask(&self, text: &str) -> String {
        let mut out = text.to_owned();
        for needle in &self.needles {
            if out.contains(needle.as_str()) {
                out = out.replace(needle.as_str(), MASK);
            }
        }
        out
    }

    // 줄을 나눠 받을 때 값이 경계에 걸쳐도 놓치지 않게, 아직 안전하지 않은 꼬리 길이를 알려 준다.
    pub fn longest(&self) -> usize {
        self.needles.first().map_or(0, |n| n.len())
    }
}

fn percent(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{MASK, Masker};

    #[test]
    fn masks_the_value_and_its_encodings() {
        let masker = Masker::new(["s3cr3t/value+"]);
        let text = "a s3cr3t/value+ b czNjcjN0L3ZhbHVlKw== c s3cr3t%2Fvalue%2B d 73336372337";
        let out = masker.mask(text);
        assert!(!out.contains("s3cr3t"));
        assert!(!out.contains("czNjcjN0L3ZhbHVlKw"));
        assert_eq!(out.matches(MASK).count(), 3);
    }

    #[test]
    fn leaves_short_values_alone() {
        let masker = Masker::new(["on"]);
        assert!(masker.is_empty());
        assert_eq!(masker.mask("turn on"), "turn on");
    }
}
