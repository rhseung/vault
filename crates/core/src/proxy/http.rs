// 프록시가 읽는 HTTP/1.1 머리. 본문은 데몬이 바이트로 흘려보낸다.
pub const HEAD_MAX: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Head {
    pub method: String,
    pub target: String,
    pub version: String,
    pub headers: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Body {
    None,
    Length(u64),
    Chunked,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HeadError {
    #[error("malformed request line")]
    Line,
    #[error("malformed header")]
    Header,
    #[error("request head is too large")]
    TooLarge,
}

pub fn head_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n").map(|at| at + 4)
}

impl Head {
    pub fn parse(bytes: &[u8]) -> Result<Self, HeadError> {
        if bytes.len() > HEAD_MAX {
            return Err(HeadError::TooLarge);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| HeadError::Header)?;
        let mut lines = text.split("\r\n");
        let mut first = lines.next().ok_or(HeadError::Line)?.split(' ');
        let (Some(method), Some(target), Some(version), None) =
            (first.next(), first.next(), first.next(), first.next())
        else {
            return Err(HeadError::Line);
        };
        if method.is_empty() || target.is_empty() || !version.starts_with("HTTP/1.") {
            return Err(HeadError::Line);
        }
        let mut headers = Vec::new();
        for line in lines.take_while(|l| !l.is_empty()) {
            let (name, value) = line.split_once(':').ok_or(HeadError::Header)?;
            if name.is_empty() || name.contains(' ') {
                return Err(HeadError::Header);
            }
            headers.push((name.to_owned(), value.trim().to_owned()));
        }
        Ok(Self {
            method: method.to_owned(),
            target: target.to_owned(),
            version: version.to_owned(),
            headers,
        })
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn set(&mut self, name: &str, value: &str) {
        self.remove(name);
        self.headers.push((name.to_owned(), value.to_owned()));
    }

    pub fn remove(&mut self, name: &str) {
        self.headers.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
    }

    pub fn body(&self) -> Body {
        if self
            .header("transfer-encoding")
            .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"))
        {
            Body::Chunked
        } else {
            match self.header("content-length").and_then(|v| v.parse().ok()) {
                Some(0) | None => Body::None,
                Some(n) => Body::Length(n),
            }
        }
    }

    // `GET http://host/path` 같은 프록시 요청을 서버에 보낼 `GET /path`로 바꾸고 호스트를 돌려준다.
    pub fn to_origin(&mut self) -> Option<String> {
        let rest = self.target.strip_prefix("http://")?;
        let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let authority = authority.to_owned();
        self.target = if path.is_empty() {
            "/".to_owned()
        } else {
            path.to_owned()
        };
        Some(authority)
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = format!("{} {} {}\r\n", self.method, self.target, self.version);
        for (name, value) in &self.headers {
            out.push_str(name);
            out.push_str(": ");
            out.push_str(value);
            out.push_str("\r\n");
        }
        out.push_str("\r\n");
        out.into_bytes()
    }
}

// `host:port`를 나눈다. 포트가 없으면 기본값을 쓴다.
pub fn authority(text: &str, default_port: u16) -> Option<(String, u16)> {
    let (host, port) = match text.rsplit_once(':') {
        Some((host, port)) if !host.ends_with(']') || text.starts_with('[') => (host, port.parse().ok()?),
        _ => (text, default_port),
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    (!host.is_empty()).then(|| (host.to_ascii_lowercase(), port))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_encodes() -> Result<(), Box<dyn std::error::Error>> {
        let raw = b"POST /v1/charges HTTP/1.1\r\nHost: api.stripe.com\r\nContent-Length: 12\r\nAuthorization: Bearer x\r\n\r\nbody";
        let end = head_end(raw).ok_or("missing")?;
        let mut head = Head::parse(&raw[..end])?;
        assert_eq!(head.method, "POST");
        assert_eq!(head.header("host"), Some("api.stripe.com"));
        assert_eq!(head.body(), Body::Length(12));
        head.set("connection", "close");
        let encoded = String::from_utf8(head.encode())?;
        assert!(encoded.starts_with("POST /v1/charges HTTP/1.1\r\nHost: api.stripe.com\r\n"));
        assert!(encoded.ends_with("connection: close\r\n\r\n"));
        Ok(())
    }

    #[test]
    fn chunked_and_origin_form() -> Result<(), Box<dyn std::error::Error>> {
        let mut head =
            Head::parse(b"GET http://example.com:8080/a?b HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n")?;
        assert_eq!(head.body(), Body::Chunked);
        assert_eq!(head.to_origin().as_deref(), Some("example.com:8080"));
        assert_eq!(head.target, "/a?b");
        Ok(())
    }

    #[test]
    fn rejects_bad_heads() {
        assert_eq!(Head::parse(b"GET /\r\n\r\n"), Err(HeadError::Line));
        assert_eq!(
            Head::parse(b"GET / HTTP/1.1\r\nbad\r\n\r\n"),
            Err(HeadError::Header)
        );
    }

    #[test]
    fn splits_authority() {
        assert_eq!(
            authority("api.stripe.com:443", 80),
            Some(("api.stripe.com".into(), 443))
        );
        assert_eq!(authority("Example.com", 80), Some(("example.com".into(), 80)));
        assert_eq!(authority("[::1]:8080", 80), Some(("::1".into(), 8080)));
        assert_eq!(authority(":443", 80), None);
    }
}
