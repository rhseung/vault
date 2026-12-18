use zeroize::Zeroizing;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("line {line}: {reason}")]
pub struct DotenvError {
    pub line: usize,
    pub reason: &'static str,
}

pub struct Pair {
    pub name: String,
    pub value: Zeroizing<String>,
}

impl std::fmt::Debug for Pair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pair")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

// 오류에는 값을 넣지 않는다. 줄 번호와 이유만 돌려준다.
pub fn parse(text: &str) -> Result<Vec<Pair>, DotenvError> {
    let mut pairs = Vec::new();
    let mut lines = text.lines().enumerate();
    while let Some((index, raw)) = lines.next() {
        let line = raw.trim_start();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let err = |reason| DotenvError {
            line: index + 1,
            reason,
        };
        let line = line.strip_prefix("export ").map_or(line, str::trim_start);
        let (name, rest) = line.split_once('=').ok_or_else(|| err("expected NAME=value"))?;
        let name = name.trim();
        if !is_name(name) {
            return Err(err("not an environment variable name"));
        }
        let rest = rest.trim_start();
        let value = if let Some(quote @ ('"' | '\'')) = rest.chars().next() {
            let mut body = Zeroizing::new(rest[1..].to_owned());
            loop {
                if let Some(end) = closing(&body, quote) {
                    body.truncate(end);
                    break;
                }
                let (_, next) = lines.next().ok_or_else(|| err("unterminated quote"))?;
                body.push('\n');
                body.push_str(next);
            }
            if quote == '"' { unescape(&body) } else { body }
        } else {
            let end = rest.find(" #").unwrap_or(rest.len());
            Zeroizing::new(rest[..end].trim_end().to_owned())
        };
        pairs.push(Pair {
            name: name.to_owned(),
            value,
        });
    }
    Ok(pairs)
}

pub fn is_name(name: &str) -> bool {
    name.chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn closing(body: &str, quote: char) -> Option<usize> {
    let mut escaped = false;
    for (i, c) in body.char_indices() {
        match c {
            '\\' if quote == '"' && !escaped => escaped = true,
            c if c == quote && !escaped => return Some(i),
            _ => escaped = false,
        }
    }
    None
}

fn unescape(body: &str) -> Zeroizing<String> {
    let mut out = Zeroizing::new(String::with_capacity(body.len()));
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

// 브라우저 번들에 그대로 들어가는 값이나 설정 값은 비밀이 아니라 vault.toml에 평문으로 둔다.
pub fn is_public(name: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "NEXT_PUBLIC_",
        "VITE_",
        "PUBLIC_",
        "EXPO_PUBLIC_",
        "REACT_APP_",
        "NUXT_PUBLIC_",
        "GATSBY_",
    ];
    const NAMES: &[&str] = &["NODE_ENV", "LOG_LEVEL", "PORT", "HOST", "TZ", "DEBUG", "RUST_LOG"];
    PREFIXES.iter().any(|p| name.starts_with(p)) || NAMES.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::{is_public, parse};

    #[test]
    fn parses_common_forms() -> Result<(), super::DotenvError> {
        let text = "# c\nexport A=1\nB = two words # note\nC=\"line\\nnext \\\"q\\\"\"\nD='raw \\n'\nE=\"multi\nline\"\nF=\n";
        let pairs = parse(text)?;
        let got: Vec<(&str, &str)> = pairs
            .iter()
            .map(|p| (p.name.as_str(), p.value.as_str()))
            .collect();
        assert_eq!(
            got,
            vec![
                ("A", "1"),
                ("B", "two words"),
                ("C", "line\nnext \"q\""),
                ("D", "raw \\n"),
                ("E", "multi\nline"),
                ("F", ""),
            ]
        );
        Ok(())
    }

    #[test]
    fn errors_name_the_line_not_the_value() {
        let error = parse("A=1\nB=\"hunter2").err();
        assert_eq!(error.as_ref().map(|e| e.line), Some(2));
        assert!(!format!("{error:?}").contains("hunter2"));
        assert!(parse("1A=x").is_err());
    }

    #[test]
    fn public_names() {
        assert!(is_public("NEXT_PUBLIC_SUPABASE_URL"));
        assert!(!is_public("DATABASE_URL"));
    }
}
