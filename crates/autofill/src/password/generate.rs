use rand_core::TryCryptoRng;
use vault_core::model::Secret;

use super::rules::{DIGIT, Policy};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Style {
    Random(Policy),
    // 발음할 수 있는 여섯 글자 묶음을 하이픈으로 잇는다. 대문자 하나와 숫자 하나를 넣는다.
    Memorable { words: usize },
    Pin { length: usize },
}

#[derive(Debug)]
pub struct Generator<'a, R: TryCryptoRng + ?Sized> {
    rng: &'a mut R,
}

#[derive(Debug)]
pub struct RngFailed;

impl std::fmt::Display for RngFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the random number source failed")
    }
}

impl std::error::Error for RngFailed {}

const CONSONANTS: &[u8] = b"bcdfghjkmnprstvwxz";
const VOWELS: &[u8] = b"aeiouy";
const TRIES: usize = 100;

impl<'a, R: TryCryptoRng + ?Sized> Generator<'a, R> {
    pub fn new(rng: &'a mut R) -> Self {
        Self { rng }
    }

    // 나머지 편향이 없게 범위를 넘는 값은 버리고 다시 뽑는다.
    fn below(&mut self, n: usize) -> Result<usize, RngFailed> {
        let n = u64::try_from(n).map_err(|_| RngFailed)?;
        if n == 0 {
            return Ok(0);
        }
        let zone = u64::MAX - (u64::MAX % n);
        loop {
            let x = self.rng.try_next_u64().map_err(|_| RngFailed)?;
            if x < zone {
                return usize::try_from(x % n).map_err(|_| RngFailed);
            }
        }
    }

    fn pick<T: Copy>(&mut self, set: &[T]) -> Result<T, RngFailed> {
        let i = self.below(set.len())?;
        set.get(i).copied().ok_or(RngFailed)
    }

    fn shuffle<T>(&mut self, items: &mut [T]) -> Result<(), RngFailed> {
        for i in (1..items.len()).rev() {
            let j = self.below(i + 1)?;
            items.swap(i, j);
        }
        Ok(())
    }

    pub fn random(&mut self, policy: &Policy) -> Result<Secret, RngFailed> {
        let length = policy.length.max(policy.required.len()).max(1);
        let pattern = policy.pattern.as_deref().and_then(full_match);
        for _ in 0..TRIES {
            let mut chars = Vec::with_capacity(length);
            for set in &policy.required {
                chars.push(self.pick(set)?);
            }
            while chars.len() < length {
                chars.push(self.pick(&policy.allowed)?);
            }
            self.shuffle(&mut chars)?;
            let text: String = chars.iter().collect();
            let lower = text.to_lowercase();
            if policy
                .max_consecutive
                .is_none_or(|max| longest_run(&chars) <= max)
                && policy
                    .max_sequence
                    .is_none_or(|max| longest_sequence(&chars) <= max)
                && !policy
                    .avoid
                    .iter()
                    .any(|word| !word.is_empty() && lower.contains(&word.to_lowercase()))
                && pattern.as_ref().is_none_or(|re| re.is_match(&text))
            {
                return Ok(Secret::new(text));
            }
        }
        Err(RngFailed)
    }

    pub fn memorable(&mut self, words: usize) -> Result<Secret, RngFailed> {
        let words = words.max(2);
        let mut groups: Vec<Vec<u8>> = Vec::with_capacity(words);
        for _ in 0..words {
            let mut group = Vec::with_capacity(6);
            for i in 0..6 {
                group.push(if i % 2 == 0 {
                    self.pick(CONSONANTS)?
                } else {
                    self.pick(VOWELS)?
                });
            }
            groups.push(group);
        }
        let upper_group = self.below(words)?;
        let upper_at = self.below(6)?;
        if let Some(c) = groups.get_mut(upper_group).and_then(|g| g.get_mut(upper_at)) {
            c.make_ascii_uppercase();
        }
        let digit_group = self.below(words)?;
        let digit = self.pick(DIGIT.as_bytes())?;
        if let Some(group) = groups.get_mut(digit_group) {
            if self.below(2)? == 0 {
                group.insert(0, digit);
            } else {
                group.push(digit);
            }
        }
        let text = groups
            .into_iter()
            .map(|g| String::from_utf8(g).unwrap_or_default())
            .collect::<Vec<_>>()
            .join("-");
        Ok(Secret::new(text))
    }

    pub fn pin(&mut self, length: usize) -> Result<Secret, RngFailed> {
        let mut out = String::with_capacity(length);
        for _ in 0..length.max(4) {
            out.push(char::from(self.pick(DIGIT.as_bytes())?));
        }
        Ok(Secret::new(out))
    }
}

fn longest_run(chars: &[char]) -> usize {
    let mut best = 0;
    let mut run = 0;
    let mut last = None;
    for c in chars {
        run = if Some(c) == last { run + 1 } else { 1 };
        last = Some(c);
        best = best.max(run);
    }
    best
}

// 1씩 오르거나 내리는 문자 줄(abc, 987)의 가장 긴 길이. 영문은 대소문자를 가리지 않는다.
fn longest_sequence(chars: &[char]) -> usize {
    let mut best = usize::from(!chars.is_empty());
    let mut run = 1;
    let mut step = 0i64;
    for pair in chars.windows(2) {
        let (a, b) = (pair[0].to_ascii_lowercase(), pair[1].to_ascii_lowercase());
        let alike = a.is_ascii_alphanumeric()
            && b.is_ascii_alphanumeric()
            && a.is_ascii_digit() == b.is_ascii_digit();
        let diff = i64::from(u32::from(b)) - i64::from(u32::from(a));
        if alike && diff.abs() == 1 && (run == 1 || diff == step) {
            run += 1;
            step = diff;
        } else if alike && diff.abs() == 1 {
            run = 2;
            step = diff;
        } else {
            run = 1;
        }
        best = best.max(run);
    }
    best
}

// HTML pattern 속성처럼 값 전체가 맞아야 한다.
fn full_match(pattern: &str) -> Option<regex_lite::Regex> {
    regex_lite::Regex::new(&format!("^(?:{pattern})$")).ok()
}

pub fn generate<R: TryCryptoRng + ?Sized>(style: &Style, rng: &mut R) -> Result<Secret, RngFailed> {
    let mut generator = Generator::new(rng);
    match style {
        Style::Random(policy) => generator.random(policy),
        Style::Memorable { words } => generator.memorable(*words),
        Style::Pin { length } => generator.pin(*length),
    }
}

#[cfg(test)]
mod tests {
    use rand_core::{TryCryptoRng, TryRng};

    use super::{Style, generate};
    use crate::password::rules::{Policy, parse};

    // 테스트용 결정적 난수. 암호용이 아니다.
    struct Counter(u64);

    impl TryRng for Counter {
        type Error = std::convert::Infallible;

        fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
            Ok(u32::try_from(self.try_next_u64()? >> 32).unwrap_or_default())
        }

        fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            Ok(self.0)
        }

        fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Self::Error> {
            for b in dst {
                *b = u8::try_from(self.try_next_u64()? >> 56).unwrap_or_default();
            }
            Ok(())
        }
    }

    impl TryCryptoRng for Counter {}

    #[test]
    fn random_meets_every_requirement() {
        let Ok(policy) = parse(
            "minlength: 12; maxlength: 12; required: upper; required: digit; required: [!#]",
            20,
        ) else {
            unreachable!("rules should parse");
        };
        for seed in 0..50 {
            let Ok(password) = generate(&Style::Random(policy.clone()), &mut Counter(seed)) else {
                unreachable!("generation should work");
            };
            let text = password.expose();
            assert_eq!(text.chars().count(), 12);
            assert!(text.chars().any(|c| c.is_ascii_uppercase()));
            assert!(text.chars().any(|c| c.is_ascii_digit()));
            assert!(text.chars().any(|c| c == '!' || c == '#'));
        }
    }

    #[test]
    fn respects_max_consecutive() {
        let Ok(policy) = parse("required: [ab]; minlength: 10; max-consecutive: 1", 10) else {
            unreachable!("rules should parse");
        };
        let password = generate(&Style::Random(policy), &mut Counter(7)).map(|p| p.expose().to_owned());
        let Ok(text) = password else {
            unreachable!("generation should work");
        };
        assert!(text.as_bytes().windows(2).all(|w| w[0] != w[1]));
    }

    #[test]
    fn avoids_sequences_words_and_pattern_misses() {
        assert_eq!(super::longest_sequence(&"xabcz".chars().collect::<Vec<_>>()), 3);
        assert_eq!(super::longest_sequence(&"9871".chars().collect::<Vec<_>>()), 3);
        assert_eq!(super::longest_sequence(&"a1b2".chars().collect::<Vec<_>>()), 1);
        let Ok(mut policy) = parse("required: [abcd]; minlength: 6; maxlength: 6", 6) else {
            unreachable!("rules should parse");
        };
        policy.max_sequence = Some(1);
        policy.avoid = vec!["DA".into()];
        policy.pattern = Some("[a-d]*a[a-d]*".into());
        for seed in 0..20 {
            let Ok(password) = generate(&Style::Random(policy.clone()), &mut Counter(seed)) else {
                continue;
            };
            let text = password.expose();
            assert_eq!(super::longest_sequence(&text.chars().collect::<Vec<_>>()), 1);
            assert!(!text.contains("da") && text.contains('a'));
        }
    }

    #[test]
    fn memorable_and_pin_have_their_shape() {
        let Ok(words) = generate(&Style::Memorable { words: 3 }, &mut Counter(3)) else {
            unreachable!("generation should work");
        };
        assert_eq!(words.expose().split('-').count(), 3);
        assert!(words.expose().chars().any(|c| c.is_ascii_uppercase()));
        assert!(words.expose().chars().any(|c| c.is_ascii_digit()));
        let Ok(pin) = generate(&Style::Pin { length: 6 }, &mut Counter(1)) else {
            unreachable!("generation should work");
        };
        assert!(pin.expose().len() == 6 && pin.expose().chars().all(|c| c.is_ascii_digit()));
        assert_eq!(Policy::default().length, 20);
    }
}
