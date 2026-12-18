// 필드와 섹션 순서는 분수 인덱스로 둔다. 하나를 옮겨도 그 원소 하나만 바뀌어, 다른 기기의 동시 이동과 필드 단위로 합쳐진다.
const DIGITS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

pub fn between(before: Option<&str>, after: Option<&str>) -> Option<String> {
    let lo = before.unwrap_or_default().as_bytes();
    let hi = after.map(str::as_bytes);
    if !valid(lo) || hi.is_some_and(|hi| hi.is_empty() || !valid(hi) || lo >= hi) {
        return None;
    }
    let mut out = Vec::with_capacity(lo.len() + 1);
    midpoint(lo, hi, &mut out);
    String::from_utf8(out).ok()
}

// 맨 뒤에 붙일 때는 중간값 대신 한 칸씩 올린다. 계속 붙여도 키가 거의 길어지지 않는다.
pub fn after(last: Option<&str>) -> Option<String> {
    let Some(last) = last.filter(|l| !l.is_empty()) else {
        return between(None, None);
    };
    let bytes = last.as_bytes();
    if !valid(bytes) {
        return None;
    }
    let top = DIGITS[DIGITS.len() - 1];
    let out: Vec<u8> = if let Some(i) = bytes.iter().position(|&c| c != top) {
        let mut out = bytes[..=i].to_vec();
        out[i] = DIGITS[digit(bytes[i]) + 1];
        out
    } else {
        let mut out = bytes.to_vec();
        out.push(DIGITS[DIGITS.len() / 2]);
        out
    };
    String::from_utf8(out).ok()
}

fn valid(key: &[u8]) -> bool {
    key.iter().all(|c| DIGITS.contains(c)) && key.last() != Some(&b'0')
}

fn digit(c: u8) -> usize {
    DIGITS.iter().position(|&d| d == c).unwrap_or_default()
}

fn midpoint(lo: &[u8], hi: Option<&[u8]>, out: &mut Vec<u8>) {
    if let Some(hi) = hi {
        let shared = hi
            .iter()
            .enumerate()
            .take_while(|&(i, &c)| lo.get(i).copied().unwrap_or(b'0') == c)
            .count();
        if shared > 0 {
            out.extend_from_slice(&hi[..shared]);
            return midpoint(lo.get(shared..).unwrap_or_default(), Some(&hi[shared..]), out);
        }
    }
    let low = lo.first().map_or(0, |&c| digit(c));
    let high = hi.and_then(|hi| hi.first()).map_or(DIGITS.len(), |&c| digit(c));
    if high - low > 1 {
        out.push(DIGITS[(low + high).div_ceil(2)]);
    } else if let Some(hi) = hi.filter(|hi| hi.len() > 1) {
        out.push(hi[0]);
    } else {
        out.push(DIGITS[low]);
        midpoint(lo.get(1..).unwrap_or_default(), None, out);
    }
}

#[cfg(test)]
mod tests {
    use super::{after, between};

    #[test]
    fn appends_in_order() {
        let mut keys = Vec::new();
        let mut last = None;
        for _ in 0..200 {
            let next = after(last.as_deref());
            assert!(next.is_some());
            keys.push(next.clone().unwrap_or_default());
            last = next;
        }
        assert!(keys.windows(2).all(|w| w[0] < w[1]));
        assert!(keys.iter().all(|k| k.len() < 8));
    }

    #[test]
    fn fits_between_neighbours_repeatedly() {
        let lo = after(None).unwrap_or_default();
        let mut hi = after(Some(&lo)).unwrap_or_default();
        for _ in 0..100 {
            let mid = between(Some(&lo), Some(&hi)).unwrap_or_default();
            assert!(lo < mid && mid < hi, "{lo} {mid} {hi}");
            hi = mid;
        }
        let mut lo = lo;
        let hi = after(Some(&hi)).unwrap_or_default();
        for _ in 0..100 {
            let mid = between(Some(&lo), Some(&hi)).unwrap_or_default();
            assert!(lo < mid && mid < hi, "{lo} {mid} {hi}");
            lo = mid;
        }
    }

    #[test]
    fn goes_before_the_first() {
        let first = after(None).unwrap_or_default();
        let mut hi = first;
        for _ in 0..50 {
            let mid = between(None, Some(&hi)).unwrap_or_default();
            assert!(!mid.is_empty() && mid < hi);
            hi = mid;
        }
    }

    #[test]
    fn rejects_bad_bounds() {
        assert_eq!(between(Some("b"), Some("a")), None);
        assert_eq!(between(Some("a"), Some("a")), None);
        assert_eq!(between(Some("a0"), None), None);
        assert_eq!(between(Some("a-"), None), None);
    }
}
