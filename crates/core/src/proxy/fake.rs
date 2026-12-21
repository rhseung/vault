// 가짜 값은 진짜와 길이와 글자 종류가 같다. 응답의 진짜 값을 같은 길이로 바꿔야 Content-Length와 청크 크기가 그대로 맞고,
// SDK가 접두사(sk_live_, ghp_)로 형식을 검사해도 통과한다.
const PREFIX_MAX: usize = 16;

pub fn fake(real: &str, random: &[u8]) -> String {
    let keep = prefix_len(real);
    let mut out = String::with_capacity(real.len());
    out.push_str(&real[..keep]);
    for (i, c) in real[keep..].chars().enumerate() {
        let r = random.get(i % random.len().max(1)).copied().unwrap_or(0) as usize;
        out.push(match c {
            '0'..='9' => char::from(b'0' + u8::try_from(r % 10).unwrap_or(0)),
            'a'..='z' => char::from(b'a' + u8::try_from(r % 26).unwrap_or(0)),
            'A'..='Z' => char::from(b'A' + u8::try_from(r % 26).unwrap_or(0)),
            other => other,
        });
    }
    out
}

fn prefix_len(real: &str) -> usize {
    let head: String = real.chars().take(PREFIX_MAX).collect();
    let end = head.rfind(['_', '-']).map_or(0, |at| at + 1);
    // 접두사만 남고 바꿀 글자가 거의 없으면 접두사를 버린다.
    if real.len().saturating_sub(end) < 8 {
        0
    } else {
        end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_prefix_length_and_classes() {
        let real = "sk_live_51Habc9XYZ0123456789";
        let fake = fake(real, &[7, 200, 33, 91, 4, 18, 250, 61]);
        assert_eq!(fake.len(), real.len());
        assert!(fake.starts_with("sk_live_"));
        assert_ne!(fake, real);
        for (a, b) in real.chars().zip(fake.chars()) {
            assert_eq!(a.is_ascii_digit(), b.is_ascii_digit());
            assert_eq!(a.is_ascii_lowercase(), b.is_ascii_lowercase());
            assert_eq!(a.is_ascii_uppercase(), b.is_ascii_uppercase());
        }
    }

    #[test]
    fn short_values_have_no_prefix() {
        assert_eq!(prefix_len("ab_cd"), 0);
        assert_eq!(prefix_len("ghp_0123456789abcdef"), 4);
        assert_eq!(prefix_len("sk-ant-api03-0123456789"), 13);
    }
}
