use std::collections::HashMap;
use std::fmt;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair, KeyUsagePurpose};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
use rustls::{ClientConfig, ClientConnection, RootCertStore, ServerConfig, ServerConnection, StreamOwned};
use vault_core::proxy::http::{self, Body, Head, HeadError};
use vault_core::proxy::replace::Replacer;
use vault_core::proxy::rules::{self, Proxy, Route};
use vault_core::registry::AgentPolicy;
use zeroize::Zeroizing;

const IO_TIMEOUT: Duration = Duration::from_secs(120);
const LEAF_DAYS: i64 = 30;

// 프록시 세션 하나 = `vault proxy run` 한 번. 진짜 값은 이 안에만 있고 밖으로는 가짜 값만 나간다.
pub(crate) struct Session {
    pub agent: Option<String>,
    pub project: String,
    pub command: Option<String>,
    pub proxy: Proxy,
    pub secrets: Vec<Secret>,
}

pub(crate) struct Secret {
    pub name: String,
    pub policy: AgentPolicy,
    pub fake: String,
    pub real: Zeroizing<String>,
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("agent", &self.agent)
            .field("project", &self.project)
            .field(
                "secrets",
                &self.secrets.iter().map(|s| &s.name).collect::<Vec<_>>(),
            )
            .finish_non_exhaustive()
    }
}

#[derive(Default)]
pub(crate) struct Options {
    // 테스트가 가짜 서버로 보내려고 쓴다. 비어 있으면 webpki 루트와 DNS를 쓴다.
    pub roots: Option<RootCertStore>,
    pub resolve: HashMap<String, SocketAddr>,
}

pub(crate) struct Server {
    pub port: u16,
    pub ca_pem: String,
    shared: Arc<Shared>,
}

impl fmt::Debug for Server {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Server")
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

struct Shared {
    issuer: Issuer<'static, KeyPair>,
    ca_der: CertificateDer<'static>,
    sessions: Mutex<HashMap<String, Arc<Session>>>,
    leaves: Mutex<HashMap<String, Arc<ServerConfig>>>,
    client: Arc<ClientConfig>,
    resolve: HashMap<String, SocketAddr>,
}

// rustls가 ring 공급자를 양자 내성 키 교환이 없다는 이유로 deprecated 처리했다. aws-lc-rs는 C 빌드가 필요해
// 이미 ureq가 쓰는 ring을 그대로 쓴다.
#[allow(deprecated)]
fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn tls_error(e: impl fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}

impl Server {
    // CA는 데몬이 뜰 때마다 새로 만들고 메모리에만 둔다. 개인 키가 디스크에 남지 않는다.
    pub fn start(options: Options) -> io::Result<Self> {
        let key = KeyPair::generate().map_err(tls_error)?;
        let mut params = CertificateParams::new(Vec::<String>::new()).map_err(tls_error)?;
        params
            .distinguished_name
            .push(DnType::CommonName, "Vault agent proxy");
        params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        let now = time::OffsetDateTime::now_utc();
        params.not_before = now - time::Duration::days(1);
        params.not_after = now + time::Duration::days(365);
        let cert = params.self_signed(&key).map_err(tls_error)?;
        let ca_pem = cert.pem();
        let ca_der = cert.der().clone();
        let issuer = Issuer::new(params, key);

        let roots = options.roots.unwrap_or_else(|| RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        });
        let mut client = ClientConfig::builder_with_provider(provider())
            .with_safe_default_protocol_versions()
            .map_err(tls_error)?
            .with_root_certificates(roots)
            .with_no_client_auth();
        client.alpn_protocols = vec![b"http/1.1".to_vec()];

        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let shared = Arc::new(Shared {
            issuer,
            ca_der,
            sessions: Mutex::new(HashMap::new()),
            leaves: Mutex::new(HashMap::new()),
            client: Arc::new(client),
            resolve: options.resolve,
        });
        let accept = Arc::clone(&shared);
        thread::Builder::new().name("vault-proxy".into()).spawn(move || {
            for stream in listener.incoming().flatten() {
                let shared = Arc::clone(&accept);
                let _ = thread::Builder::new()
                    .name("vault-proxy-conn".into())
                    .spawn(move || {
                        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
                        let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
                        // 연결 하나의 실패는 그 연결만 끝낸다.
                        let _ = shared.serve(stream);
                    });
            }
        })?;
        Ok(Self { port, ca_pem, shared })
    }

    pub fn add(&self, token: String, session: Session) {
        self.sessions().insert(token, Arc::new(session));
    }

    pub fn remove(&self, token: &str) -> bool {
        self.sessions().remove(token).is_some()
    }

    pub fn retain(&self, mut keep: impl FnMut(&Session) -> bool) {
        self.sessions().retain(|_, s| keep(s));
    }

    pub fn clear(&self) {
        self.sessions().clear();
    }

    #[cfg(test)]
    pub fn ca_der(&self) -> CertificateDer<'static> {
        self.shared.ca_der.clone()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.sessions().len()
    }

    fn sessions(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<Session>>> {
        self.shared
            .sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

fn read_head(reader: &mut impl BufRead) -> io::Result<Option<Head>> {
    let mut raw = Vec::new();
    loop {
        let before = raw.len();
        let n = reader
            .by_ref()
            .take(http::HEAD_MAX as u64)
            .read_until(b'\n', &mut raw)?;
        if n == 0 {
            return if raw.is_empty() {
                Ok(None)
            } else {
                Err(io::ErrorKind::UnexpectedEof.into())
            };
        }
        if raw.len() > http::HEAD_MAX {
            return Err(io::Error::other(HeadError::TooLarge));
        }
        if raw[before..] == *b"\r\n" || raw[before..] == *b"\n" {
            break;
        }
    }
    Head::parse(&raw).map(Some).map_err(io::Error::other)
}

fn reply(out: &mut impl Write, status: &str, extra: &str, message: &str) -> io::Result<()> {
    write!(
        out,
        "HTTP/1.1 {status}\r\n{extra}Content-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{message}",
        message.len()
    )?;
    out.flush()
}

fn copy_body(body: Body, from: &mut impl BufRead, to: &mut impl Write) -> io::Result<()> {
    match body {
        Body::None => Ok(()),
        Body::Length(n) => {
            let copied = io::copy(&mut from.take(n), to)?;
            if copied == n {
                Ok(())
            } else {
                Err(io::ErrorKind::UnexpectedEof.into())
            }
        }
        Body::Chunked => loop {
            let mut line = Vec::new();
            from.take(1024).read_until(b'\n', &mut line)?;
            to.write_all(&line)?;
            let size = std::str::from_utf8(&line)
                .ok()
                .and_then(|l| u64::from_str_radix(l.trim().split(';').next().unwrap_or_default(), 16).ok())
                .ok_or_else(|| io::Error::other("bad chunk size"))?;
            if size == 0 {
                // 끝 청크 뒤의 trailer를 빈 줄까지 넘긴다.
                loop {
                    let mut trailer = Vec::new();
                    from.take(8192).read_until(b'\n', &mut trailer)?;
                    to.write_all(&trailer)?;
                    if trailer.is_empty() || trailer == b"\r\n" || trailer == b"\n" {
                        return Ok(());
                    }
                }
            }
            io::copy(&mut from.take(size + 2), to)?;
        },
    }
}

impl Shared {
    fn serve(self: &Arc<Self>, stream: TcpStream) -> io::Result<()> {
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut writer = stream;
        let Some(mut head) = read_head(&mut reader)? else {
            return Ok(());
        };
        let Some(session) = self.session(&head) else {
            return reply(
                &mut writer,
                "407 Proxy Authentication Required",
                "Proxy-Authenticate: Basic realm=\"vault\"\r\n",
                "vault proxy: run the command with `vault proxy run`\n",
            );
        };
        if head.method.eq_ignore_ascii_case("CONNECT") {
            let Some((host, port)) = http::authority(&head.target, 443) else {
                return reply(
                    &mut writer,
                    "400 Bad Request",
                    "",
                    "vault proxy: bad CONNECT target\n",
                );
            };
            return match session.proxy.route(&host) {
                Route::Block => blocked(&mut writer, &host),
                Route::Pass => {
                    let upstream = self.connect(&host, port)?;
                    writer.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")?;
                    let pending = reader.buffer().to_vec();
                    tunnel(reader.into_inner(), upstream, &pending)
                }
                Route::Inject => {
                    writer.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")?;
                    drop(reader);
                    self.intercept(writer, &host, port, &session)
                }
            };
        }
        // 평문 HTTP에는 진짜 값을 싣지 않는다. pass 호스트만 그대로 보낸다.
        let Some((host, port)) = head.to_origin().and_then(|a| http::authority(&a, 80)) else {
            return reply(
                &mut writer,
                "400 Bad Request",
                "",
                "vault proxy: expected an absolute URL\n",
            );
        };
        if session.proxy.route(&host) != Route::Pass {
            return blocked(&mut writer, &host);
        }
        head.remove("proxy-authorization");
        head.remove("proxy-connection");
        head.set("Connection", "close");
        let mut upstream = self.connect(&host, port)?;
        upstream.write_all(&head.encode())?;
        copy_body(head.body(), &mut reader, &mut upstream)?;
        io::copy(&mut upstream, &mut writer)?;
        Ok(())
    }

    fn session(&self, head: &Head) -> Option<Arc<Session>> {
        let value = head.header("proxy-authorization")?;
        let (scheme, encoded) = value.split_once(' ')?;
        if !scheme.eq_ignore_ascii_case("basic") {
            return None;
        }
        let decoded = Zeroizing::new(STANDARD.decode(encoded.trim()).ok()?);
        let text = std::str::from_utf8(&decoded).ok()?;
        let (_, token) = text.split_once(':')?;
        self.sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(token)
            .cloned()
    }

    fn connect(&self, host: &str, port: u16) -> io::Result<TcpStream> {
        let addr = match self.resolve.get(host) {
            Some(addr) => *addr,
            None => (host, port)
                .to_socket_addrs()?
                .next()
                .ok_or_else(|| io::Error::other("no address"))?,
        };
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(15))?;
        stream.set_read_timeout(Some(IO_TIMEOUT))?;
        stream.set_write_timeout(Some(IO_TIMEOUT))?;
        Ok(stream)
    }

    fn leaf(&self, host: &str) -> io::Result<Arc<ServerConfig>> {
        let mut leaves = self.leaves.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(config) = leaves.get(host) {
            return Ok(Arc::clone(config));
        }
        let key = KeyPair::generate().map_err(tls_error)?;
        let mut params = CertificateParams::new(vec![host.to_owned()]).map_err(tls_error)?;
        params.distinguished_name.push(DnType::CommonName, host);
        let now = time::OffsetDateTime::now_utc();
        params.not_before = now - time::Duration::days(1);
        params.not_after = now + time::Duration::days(LEAF_DAYS);
        let cert = params.signed_by(&key, &self.issuer).map_err(tls_error)?;
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der()));
        let mut config = ServerConfig::builder_with_provider(provider())
            .with_safe_default_protocol_versions()
            .map_err(tls_error)?
            .with_no_client_auth()
            .with_single_cert(vec![cert.der().clone(), self.ca_der.clone()], key)
            .map_err(tls_error)?;
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        let config = Arc::new(config);
        leaves.insert(host.to_owned(), Arc::clone(&config));
        Ok(config)
    }

    // 규칙 호스트의 TLS를 풀어 요청 하나를 처리한다. 응답은 `Connection: close`로 받아 끝까지 흘린다.
    fn intercept(&self, stream: TcpStream, host: &str, port: u16, session: &Session) -> io::Result<()> {
        let conn = ServerConnection::new(self.leaf(host)?).map_err(tls_error)?;
        let mut client = BufReader::new(StreamOwned::new(conn, stream));
        let Some(mut head) = read_head(&mut client)? else {
            return Ok(());
        };
        for rule in session.proxy.matching(host, &head.method, &head.target) {
            if let Some(secret) = session.secrets.iter().find(|s| s.name == rule.secret) {
                rules::inject(&mut head.headers, rule, &secret.fake, &secret.real);
            }
        }
        // 응답을 바이트 그대로 다시 쓰려면 압축되지 않은 본문이어야 한다.
        head.set("Accept-Encoding", "identity");
        head.set("Connection", "close");
        let name = ServerName::try_from(host.to_owned()).map_err(tls_error)?;
        let tls = ClientConnection::new(Arc::clone(&self.client), name).map_err(tls_error)?;
        let mut upstream = StreamOwned::new(tls, self.connect(host, port)?);
        let body = head.body();
        let encoded = Zeroizing::new(head.encode());
        drop(head);
        upstream.write_all(&encoded)?;
        drop(encoded);
        copy_body(body, &mut client, &mut upstream)?;
        upstream.flush()?;

        let mut replacer = Replacer::new(session.secrets.iter().map(|s| (s.real.as_str(), s.fake.as_str())));
        let mut buf = Zeroizing::new(vec![0u8; 16 * 1024]);
        let client = client.get_mut();
        loop {
            let n = match upstream.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                // 서버가 close_notify 없이 끊는 경우가 흔하다. 여기까지 받은 것으로 끝낸다.
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
                Err(e) => return Err(e),
            };
            client.write_all(&replacer.feed(&buf[..n]))?;
        }
        client.write_all(&replacer.finish())?;
        client.flush()?;
        client.conn.send_close_notify();
        client.flush()
    }
}

fn blocked(out: &mut impl Write, host: &str) -> io::Result<()> {
    reply(
        out,
        "403 Forbidden",
        "",
        &format!("vault proxy: {host} is not in [proxy] rules or pass of vault.toml\n"),
    )
}

fn tunnel(client: TcpStream, upstream: TcpStream, pending: &[u8]) -> io::Result<()> {
    let mut up_write = upstream.try_clone()?;
    up_write.write_all(pending)?;
    let mut client_read = client.try_clone()?;
    let forward = thread::spawn(move || {
        let _ = io::copy(&mut client_read, &mut up_write);
        let _ = up_write.shutdown(Shutdown::Write);
    });
    let mut up_read = upstream;
    let mut client_write = client;
    let _ = io::copy(&mut up_read, &mut client_write);
    let _ = client_write.shutdown(Shutdown::Write);
    let _ = forward.join();
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, TcpListener, TcpStream};
    use std::sync::Arc;
    use std::sync::mpsc;

    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use rcgen::{CertificateParams, KeyPair};
    use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
    use rustls::{
        ClientConfig, ClientConnection, RootCertStore, ServerConfig, ServerConnection, StreamOwned,
    };
    use vault_core::proxy::rules::Proxy;
    use vault_core::registry::AgentPolicy;
    use zeroize::Zeroizing;

    use super::{Options, Secret, Server, Session, provider, read_head};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    const FAKE: &str = "sk_test_FAKEfake0000";
    const REAL: &str = "sk_test_REALreal1111";

    // api.test 역할을 하는 HTTPS 서버. 받은 Authorization을 돌려주고, 본문에 진짜 값을 섞어 보낸다.
    fn upstream()
    -> Result<(RootCertStore, std::net::SocketAddr, mpsc::Receiver<String>), Box<dyn std::error::Error>> {
        let key = KeyPair::generate()?;
        let cert = CertificateParams::new(vec!["api.test".to_owned()])?.self_signed(&key)?;
        let mut roots = RootCertStore::empty();
        roots.add(cert.der().clone())?;
        let config = Arc::new(
            ServerConfig::builder_with_provider(provider())
                .with_safe_default_protocol_versions()?
                .with_no_client_auth()
                .with_single_cert(
                    vec![cert.der().clone()],
                    PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
                )?,
        );
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let addr = listener.local_addr()?;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let Ok((stream, _)) = listener.accept() else {
                return;
            };
            let Ok(conn) = ServerConnection::new(config) else {
                return;
            };
            let mut tls = std::io::BufReader::new(StreamOwned::new(conn, stream));
            let Ok(Some(head)) = read_head(&mut tls) else {
                return;
            };
            let _ = tx.send(format!(
                "{} {} auth={} enc={}",
                head.method,
                head.target,
                head.header("authorization").unwrap_or_default(),
                head.header("accept-encoding").unwrap_or_default()
            ));
            let body = format!("{{\"key\":\"{REAL}\"}}");
            let tls = tls.get_mut();
            let _ = write!(
                tls,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            tls.conn.send_close_notify();
            let _ = tls.flush();
        });
        Ok((roots, addr, rx))
    }

    fn connect(port: u16, host: &str, token: Option<&str>) -> std::io::Result<(TcpStream, String)> {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
        let auth = token.map_or_else(String::new, |t| {
            format!(
                "Proxy-Authorization: Basic {}\r\n",
                STANDARD.encode(format!("vault:{t}"))
            )
        });
        write!(
            stream,
            "CONNECT {host}:443 HTTP/1.1\r\nHost: {host}:443\r\n{auth}\r\n"
        )?;
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            if stream.read(&mut byte)? == 0 {
                break;
            }
            head.push(byte[0]);
        }
        Ok((stream, String::from_utf8_lossy(&head).into_owned()))
    }

    fn server(roots: RootCertStore, addr: std::net::SocketAddr) -> std::io::Result<Server> {
        let server = Server::start(Options {
            roots: Some(roots),
            resolve: [("api.test".to_owned(), addr)].into(),
        })?;
        let proxy: Proxy = toml::from_str(
            r#"
pass = ["pass.test"]
[rules.key]
secret = "KEY"
host = "api.test"
"#,
        )
        .map_err(std::io::Error::other)?;
        server.add(
            "t0ken".into(),
            Session {
                agent: None,
                project: "/p".into(),
                command: None,
                proxy,
                secrets: vec![Secret {
                    name: "KEY".into(),
                    policy: AgentPolicy::Proxy,
                    fake: FAKE.into(),
                    real: Zeroizing::new(REAL.into()),
                }],
            },
        );
        Ok(server)
    }

    #[test]
    fn swaps_the_fake_for_the_real_value_and_back() -> TestResult {
        let (roots, addr, seen) = upstream()?;
        let server = server(roots, addr)?;
        let (stream, head) = connect(server.port, "api.test", Some("t0ken"))?;
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");

        let mut trust = RootCertStore::empty();
        trust.add(server.ca_der())?;
        let config = ClientConfig::builder_with_provider(provider())
            .with_safe_default_protocol_versions()?
            .with_root_certificates(trust)
            .with_no_client_auth();
        let conn = ClientConnection::new(Arc::new(config), ServerName::try_from("api.test")?)?;
        let mut tls = StreamOwned::new(conn, stream);
        write!(
            tls,
            "GET /v1/balance HTTP/1.1\r\nHost: api.test\r\nAuthorization: Bearer {FAKE}\r\nAccept-Encoding: gzip\r\n\r\n"
        )?;
        tls.flush()?;
        let mut response = Vec::new();
        match tls.read_to_end(&mut response) {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {}
            Err(e) => return Err(e.into()),
        }
        let response = String::from_utf8(response)?;

        assert_eq!(
            seen.recv()?,
            format!("GET /v1/balance auth=Bearer {REAL} enc=identity")
        );
        assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
        assert!(
            response.ends_with(&format!("{{\"key\":\"{FAKE}\"}}")),
            "{response}"
        );
        assert!(!response.contains(REAL));
        Ok(())
    }

    #[test]
    fn refuses_hosts_outside_the_rules_and_strangers() -> TestResult {
        let (roots, addr, _seen) = upstream()?;
        let server = server(roots, addr)?;
        let (_, head) = connect(server.port, "evil.test", Some("t0ken"))?;
        assert!(head.starts_with("HTTP/1.1 403"), "{head}");
        let (_, head) = connect(server.port, "api.test", None)?;
        assert!(head.starts_with("HTTP/1.1 407"), "{head}");
        let (_, head) = connect(server.port, "api.test", Some("wrong"))?;
        assert!(head.starts_with("HTTP/1.1 407"), "{head}");

        assert!(server.remove("t0ken"));
        assert_eq!(server.len(), 0);
        let (_, head) = connect(server.port, "api.test", Some("t0ken"))?;
        assert!(head.starts_with("HTTP/1.1 407"), "{head}");
        Ok(())
    }
}
