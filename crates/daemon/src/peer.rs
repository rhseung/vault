use std::io;
use std::os::unix::net::UnixStream;

use nix::unistd::geteuid;

// 소켓 폴더가 0700이어도 root나 같은 폴더를 연 다른 사용자의 연결을 한 번 더 막는다.
pub fn same_user(stream: &UnixStream) -> io::Result<bool> {
    Ok(peer_uid(stream)? == geteuid().as_raw())
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn peer_uid(stream: &UnixStream) -> io::Result<u32> {
    use nix::sys::socket::{getsockopt, sockopt::PeerCredentials};
    getsockopt(stream, PeerCredentials)
        .map(|credentials| credentials.uid())
        .map_err(io::Error::from)
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn peer_uid(stream: &UnixStream) -> io::Result<u32> {
    nix::unistd::getpeereid(stream)
        .map(|(uid, _)| uid.as_raw())
        .map_err(io::Error::from)
}
