// 칸 속성은 "postalCode", "user_name", "zip-code"처럼 제각각이라 비교 전에 낱말 사이를 공백 하나로 맞춘다.
pub fn words(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev: Option<char> = None;
    for c in raw.chars() {
        let boundary = prev.is_some_and(|p| p.is_lowercase() && c.is_uppercase());
        if (boundary || !c.is_alphanumeric()) && !out.ends_with(' ') && !out.is_empty() {
            out.push(' ');
        }
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        }
        prev = Some(c);
    }
    out.trim_end().to_owned()
}

pub fn compact(raw: &str) -> String {
    words(raw).replace(' ', "")
}

// 짧은 쪽이 긴 쪽에 통째로 들어 있으면 같은 것으로 본다("학번" ⊂ "학번 student id"). 아니면 글자 두 개씩 묶어 겹치는 비율(Dice)을 쓴다.
pub fn similarity(a: &str, b: &str) -> f32 {
    let (a, b) = (compact(a), compact(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    let (short, long) = if a.chars().count() <= b.chars().count() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    if short.chars().count() >= 2 && long.contains(short.as_str()) {
        return 0.9;
    }
    let pairs = |s: &str| -> Vec<(char, char)> {
        let chars: Vec<char> = s.chars().collect();
        chars.windows(2).map(|w| (w[0], w[1])).collect()
    };
    let (pa, mut pb) = (pairs(&a), pairs(&b));
    let total = pa.len() + pb.len();
    if total == 0 {
        return 0.0;
    }
    let mut shared = 0;
    for pair in &pa {
        if let Some(i) = pb.iter().position(|p| p == pair) {
            pb.swap_remove(i);
            shared += 1;
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let score = (2 * shared) as f32 / total as f32;
    score
}

#[cfg(test)]
mod tests {
    use super::{compact, similarity, words};

    #[test]
    fn splits_attribute_names_into_words() {
        assert_eq!(words("postalCode"), "postal code");
        assert_eq!(words("user_name--field"), "user name field");
        assert_eq!(words("  새 비밀번호 "), "새 비밀번호");
        assert_eq!(compact("Zip-Code"), "zipcode");
    }

    #[test]
    fn treats_a_contained_label_as_close() {
        assert!(similarity("학번", "학번(Student ID)") >= 0.9);
        assert!(similarity("Student ID", "student-id") >= 0.99);
        assert!(similarity("학번", "사번") < 0.5);
        assert!(similarity("우편 번호", "우편번호") >= 0.99);
    }
}
