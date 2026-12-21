use std::fmt::Write as _;

// macOS sandbox-exec(SBPL) 프로필. 밖으로 나가는 연결은 이 기기 안(프록시, 개발 서버, 유닉스 소켓)만 열고,
// 자격 증명이 있는 폴더는 읽지도 쓰지도 못하게 한다. 마지막에 맞는 규칙이 이기므로 deny를 allow 뒤에 둔다.
pub const PRIVATE: &[&str] = &[
    ".ssh",
    ".aws",
    ".gnupg",
    ".kube",
    ".docker",
    ".config/gh",
    ".config/vault",
    ".netrc",
];

pub fn profile(home: &str, extra: &[String]) -> String {
    let mut out = String::from(
        "(version 1)\n(allow default)\n(deny network-outbound)\n(allow network-outbound (remote ip \"localhost:*\"))\n(allow network-outbound (remote unix-socket))\n",
    );
    let home = home.trim_end_matches('/');
    let paths = PRIVATE
        .iter()
        .map(|p| format!("{home}/{p}"))
        .chain(extra.iter().cloned());
    for path in paths {
        let _ = writeln!(out, "(deny file-read* file-write* (subpath {}))", quote(&path));
    }
    out
}

fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        if matches!(c, '"' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_network_and_private_folders() -> Result<(), Box<dyn std::error::Error>> {
        let p = profile("/Users/me/", &["/Users/me/Library/Group \"x\"".into()]);
        assert!(p.starts_with("(version 1)\n(allow default)\n(deny network-outbound)\n"));
        assert!(p.contains("(deny file-read* file-write* (subpath \"/Users/me/.ssh\"))"));
        assert!(p.contains("(subpath \"/Users/me/Library/Group \\\"x\\\"\")"));
        let deny_net = p.find("(deny network-outbound)").ok_or("missing")?;
        let allow_local = p.find("localhost:*").ok_or("missing")?;
        assert!(deny_net < allow_local);
        Ok(())
    }
}
