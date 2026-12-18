use std::io::{self, Read, Write};

// 브라우저는 메시지 하나를 1MB까지만 받는다. 넘는 응답은 보내지 않고 오류로 바꾼다.
pub const MAX_OUTGOING: usize = 1024 * 1024;
const MAX_INCOMING: usize = 64 * 1024 * 1024;

pub fn read(input: &mut impl Read) -> io::Result<Option<Vec<u8>>> {
    let mut len = [0; 4];
    match input.read_exact(&mut len) {
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        other => other?,
    }
    let len = usize::try_from(u32::from_ne_bytes(len)).map_err(io::Error::other)?;
    if len > MAX_INCOMING {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "message too large"));
    }
    let mut body = vec![0; len];
    input.read_exact(&mut body)?;
    Ok(Some(body))
}

pub fn write(output: &mut impl Write, body: &[u8]) -> io::Result<()> {
    if body.len() > MAX_OUTGOING {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "message too large"));
    }
    let len = u32::try_from(body.len()).map_err(io::Error::other)?;
    output.write_all(&len.to_ne_bytes())?;
    output.write_all(body)?;
    output.flush()
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    #[test]
    fn round_trips() {
        let mut buffer = Vec::new();
        assert!(super::write(&mut buffer, br#"{"op":"item.get"}"#).is_ok());
        let mut cursor = Cursor::new(buffer);
        assert_eq!(
            super::read(&mut cursor).ok().flatten().as_deref(),
            Some(&br#"{"op":"item.get"}"#[..])
        );
        assert!(matches!(super::read(&mut cursor), Ok(None)));
    }
}
