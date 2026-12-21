use zeroize::Zeroizing;

// 응답 흐름에서 진짜 값을 같은 길이의 가짜로 바꾼다. 조각 경계에 걸친 값을 놓치지 않게 가장 긴 값보다 한 바이트 적게 남겨 둔다.
#[derive(Debug)]
pub struct Replacer {
    pairs: Vec<(Zeroizing<Vec<u8>>, Vec<u8>)>,
    keep: usize,
    carry: Zeroizing<Vec<u8>>,
}

impl Replacer {
    // 길이가 다른 쌍과 빈 값은 버린다. 같은 길이여야 바이트 수가 그대로다.
    pub fn new<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let pairs: Vec<(Zeroizing<Vec<u8>>, Vec<u8>)> = pairs
            .into_iter()
            .filter(|(real, fake)| !real.is_empty() && real.len() == fake.len())
            .map(|(real, fake)| (Zeroizing::new(real.as_bytes().to_vec()), fake.as_bytes().to_vec()))
            .collect();
        let keep = pairs.iter().map(|(r, _)| r.len()).max().unwrap_or(1) - 1;
        Self {
            pairs,
            keep,
            carry: Zeroizing::new(Vec::new()),
        }
    }

    pub fn feed(&mut self, input: &[u8]) -> Vec<u8> {
        self.carry.extend_from_slice(input);
        self.swap();
        let ready = self.carry.len().saturating_sub(self.keep);
        let mut out: Vec<u8> = self.carry.drain(..ready).collect();
        out.shrink_to_fit();
        out
    }

    pub fn finish(&mut self) -> Vec<u8> {
        self.swap();
        std::mem::take(&mut *self.carry)
    }

    fn swap(&mut self) {
        let buf = &mut *self.carry;
        let mut at = 0;
        while at < buf.len() {
            let hit = self.pairs.iter().find(|(real, _)| buf[at..].starts_with(real));
            match hit {
                Some((real, fake)) => {
                    buf[at..at + real.len()].copy_from_slice(fake);
                    at += real.len();
                }
                None => at += 1,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(replacer: &mut Replacer, chunks: &[&[u8]]) -> Vec<u8> {
        let mut out = Vec::new();
        for chunk in chunks {
            out.extend(replacer.feed(chunk));
        }
        out.extend(replacer.finish());
        out
    }

    #[test]
    fn replaces_across_chunk_boundaries() {
        let mut r = Replacer::new([("sk_real_123", "sk_fake_987")]);
        let out = run(
            &mut r,
            &[b"{\"key\":\"sk_re", b"al_1", b"23\",\"again\":\"sk_real_123\"}"],
        );
        assert_eq!(out, b"{\"key\":\"sk_fake_987\",\"again\":\"sk_fake_987\"}");
    }

    #[test]
    fn byte_at_a_time() {
        let mut r = Replacer::new([("abcdef", "uvwxyz"), ("12", "34")]);
        let input = b"xxabcdefyy12abcde";
        let chunks: Vec<&[u8]> = input.chunks(1).collect();
        assert_eq!(run(&mut r, &chunks), b"xxuvwxyzyy34abcde");
    }

    #[test]
    fn drops_pairs_of_different_length() {
        let mut r = Replacer::new([("abc", "de"), ("", "")]);
        assert_eq!(run(&mut r, &[b"abc"]), b"abc");
    }
}
