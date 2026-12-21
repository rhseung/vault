// OpenSSH 에이전트 프로토콜(draft-miller-ssh-agent). 메시지 하나 = u32 길이 + 본문.
pub const FAILURE: u8 = 5;
pub const SUCCESS: u8 = 6;
pub const REQUEST_IDENTITIES: u8 = 11;
pub const IDENTITIES_ANSWER: u8 = 12;
pub const SIGN_REQUEST: u8 = 13;
pub const SIGN_RESPONSE: u8 = 14;

pub const RSA_SHA2_256: u32 = 2;
pub const RSA_SHA2_512: u32 = 4;

// 에이전트 메시지는 이보다 클 일이 없다. 더 큰 길이는 끊는다.
pub const FRAME_MAX: usize = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    RequestIdentities,
    Sign { key: Vec<u8>, data: Vec<u8>, flags: u32 },
    Other(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("malformed ssh agent message")]
pub struct Malformed;

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn u32(&mut self) -> Result<u32, Malformed> {
        let (head, rest) = self.0.split_first_chunk::<4>().ok_or(Malformed)?;
        self.0 = rest;
        Ok(u32::from_be_bytes(*head))
    }

    fn string(&mut self) -> Result<Vec<u8>, Malformed> {
        let len = usize::try_from(self.u32()?).map_err(|_| Malformed)?;
        if len > self.0.len() {
            return Err(Malformed);
        }
        let (value, rest) = self.0.split_at(len);
        self.0 = rest;
        Ok(value.to_vec())
    }
}

pub fn frame_len(header: [u8; 4]) -> Result<usize, Malformed> {
    let len = usize::try_from(u32::from_be_bytes(header)).map_err(|_| Malformed)?;
    if len == 0 || len > FRAME_MAX {
        return Err(Malformed);
    }
    Ok(len)
}

impl Message {
    pub fn parse(body: &[u8]) -> Result<Self, Malformed> {
        let (&kind, rest) = body.split_first().ok_or(Malformed)?;
        match kind {
            REQUEST_IDENTITIES => Ok(Self::RequestIdentities),
            SIGN_REQUEST => {
                let mut reader = Reader(rest);
                let key = reader.string()?;
                let data = reader.string()?;
                let flags = reader.u32()?;
                Ok(Self::Sign { key, data, flags })
            }
            other => Ok(Self::Other(other)),
        }
    }
}

fn put_string(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&u32::try_from(bytes.len()).unwrap_or(u32::MAX).to_be_bytes());
    out.extend_from_slice(bytes);
}

fn frame(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 4);
    put_string(&mut out, body);
    out
}

pub fn identities(keys: &[(Vec<u8>, String)]) -> Vec<u8> {
    let mut body = vec![IDENTITIES_ANSWER];
    body.extend_from_slice(&u32::try_from(keys.len()).unwrap_or(u32::MAX).to_be_bytes());
    for (blob, comment) in keys {
        put_string(&mut body, blob);
        put_string(&mut body, comment.as_bytes());
    }
    frame(&body)
}

pub fn signature(blob: &[u8]) -> Vec<u8> {
    let mut body = vec![SIGN_RESPONSE];
    put_string(&mut body, blob);
    frame(&body)
}

pub fn failure() -> Vec<u8> {
    frame(&[FAILURE])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sign_requests() -> Result<(), Malformed> {
        let mut body = vec![SIGN_REQUEST];
        put_string(&mut body, b"KEY");
        put_string(&mut body, b"DATA");
        body.extend_from_slice(&RSA_SHA2_256.to_be_bytes());
        assert_eq!(
            Message::parse(&body)?,
            Message::Sign {
                key: b"KEY".to_vec(),
                data: b"DATA".to_vec(),
                flags: 2
            }
        );
        assert_eq!(Message::parse(&[REQUEST_IDENTITIES])?, Message::RequestIdentities);
        assert_eq!(Message::parse(&[27, 1, 2])?, Message::Other(27));
        assert_eq!(Message::parse(&[SIGN_REQUEST, 0, 0, 0, 9, 1]), Err(Malformed));
        assert_eq!(Message::parse(&[]), Err(Malformed));
        Ok(())
    }

    #[test]
    fn encodes_answers() {
        let answer = identities(&[(b"AB".to_vec(), "me".into())]);
        assert_eq!(
            answer,
            [
                0, 0, 0, 17, 12, 0, 0, 0, 1, 0, 0, 0, 2, b'A', b'B', 0, 0, 0, 2, b'm', b'e'
            ]
        );
        assert_eq!(failure(), [0, 0, 0, 1, 5]);
        assert_eq!(frame_len([0, 0, 0, 0]), Err(Malformed));
        assert_eq!(frame_len([0, 0, 1, 0]), Ok(256));
    }
}
