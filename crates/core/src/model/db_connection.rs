use std::fmt::Write as _;

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use zeroize::Zeroizing;

use super::Secret;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Engine {
    pub id: &'static str,
    pub scheme: &'static str,
    pub port: Option<u16>,
    // 파일 하나로 된 DB는 호스트 대신 경로를 쓴다.
    pub file: bool,
}

pub const ENGINES: &[Engine] = &[
    engine("postgres", "postgresql", 5432),
    engine("mysql", "mysql", 3306),
    engine("mariadb", "mariadb", 3306),
    engine("redis", "redis", 6379),
    engine("mongodb", "mongodb", 27017),
    engine("sqlserver", "sqlserver", 1433),
    engine("clickhouse", "clickhouse", 8123),
    engine("cockroachdb", "postgresql", 26257),
    engine("cassandra", "cassandra", 9042),
    Engine {
        id: "sqlite",
        scheme: "sqlite",
        port: None,
        file: true,
    },
];

const fn engine(id: &'static str, scheme: &'static str, port: u16) -> Engine {
    Engine {
        id,
        scheme,
        port: Some(port),
        file: false,
    }
}

const ALIASES: &[(&str, &str)] = &[
    ("postgresql", "postgres"),
    ("pg", "postgres"),
    ("supabase", "postgres"),
    ("neon", "postgres"),
    ("rediss", "redis"),
    ("mongodb+srv", "mongodb"),
    ("mssql", "sqlserver"),
    ("sqlite3", "sqlite"),
    ("file", "sqlite"),
];

pub fn engine_named(name: &str) -> Option<&'static Engine> {
    let name = name.to_ascii_lowercase();
    let id = ALIASES
        .iter()
        .find(|(alias, _)| *alias == name)
        .map_or(name.as_str(), |(_, id)| id);
    ENGINES.iter().find(|e| e.id == id)
}

// userinfo에 들어갈 수 없는 문자는 모두 이스케이프한다. 비밀번호의 @, :, / 때문에 주소가 깨지지 않게.
const USERINFO: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');
const QUERY: &AsciiSet = USERINFO;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DbConnection {
    pub engine: String,
    pub host: String,
    pub port: Option<u16>,
    pub user: String,
    pub password: Option<Secret>,
    pub database: String,
    pub path: String,
    pub ssl_mode: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DbUrlError {
    #[error("a connection URL looks like <engine>://user:password@host:port/database")]
    Shape,
    #[error("unknown database engine {0}")]
    Engine(String),
    #[error("the port is not a number")]
    Port,
}

impl DbConnection {
    pub fn engine(&self) -> Option<&'static Engine> {
        engine_named(&self.engine)
    }

    pub fn url(&self, with_password: bool) -> Secret {
        let Some(engine) = self.engine() else {
            return Secret::new("");
        };
        let mut out = Zeroizing::new(format!("{}://", engine.scheme));
        if engine.file {
            out.push_str(&self.path);
            return Secret::new(out.as_str());
        }
        if !self.user.is_empty() || self.password.is_some() {
            out.push_str(&utf8_percent_encode(&self.user, USERINFO).to_string());
            if let Some(password) = self.password.as_ref().filter(|_| with_password) {
                out.push(':');
                out.push_str(&Zeroizing::new(
                    utf8_percent_encode(password.expose(), USERINFO).to_string(),
                ));
            }
            out.push('@');
        }
        out.push_str(&self.host);
        if let Some(port) = self.port {
            let _ = write!(out, ":{port}");
        }
        if !self.database.is_empty() {
            out.push('/');
            out.push_str(&utf8_percent_encode(&self.database, USERINFO).to_string());
        }
        if !self.ssl_mode.is_empty() {
            let _ = write!(out, "?sslmode={}", utf8_percent_encode(&self.ssl_mode, QUERY));
        }
        Secret::new(out.as_str())
    }

    // TablePlus는 연결 URL을 그대로 열고, name·env·statusColor 쿼리로 이름과 색을 받는다.
    pub fn tableplus_url(&self, name: &str, environment: &str) -> Secret {
        let base = self.url(true);
        let mut out = Zeroizing::new(base.expose().to_owned());
        let joiner = if out.contains('?') { '&' } else { '?' };
        out.push(joiner);
        let _ = write!(out, "name={}", utf8_percent_encode(name, QUERY));
        if let Some((env, color)) = tableplus_environment(environment) {
            let _ = write!(out, "&env={env}&statusColor={color}");
        }
        Secret::new(out.as_str())
    }

    pub fn parse_url(text: &str) -> Result<Self, DbUrlError> {
        let (scheme, rest) = text.trim().split_once("://").ok_or(DbUrlError::Shape)?;
        let engine = engine_named(scheme).ok_or_else(|| DbUrlError::Engine(scheme.to_owned()))?;
        let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
        let ssl_mode = query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(k, _)| matches!(*k, "sslmode" | "ssl-mode" | "ssl"))
            .map_or_default(|(_, v)| decode(v));
        if engine.file {
            return Ok(Self {
                engine: engine.id.to_owned(),
                path: decode(rest),
                ssl_mode,
                ..Self::default()
            });
        }
        let (authority, database) = rest.split_once('/').unwrap_or((rest, ""));
        let (userinfo, hostport) = authority.rsplit_once('@').unwrap_or(("", authority));
        let (user, password) = match userinfo.split_once(':') {
            Some((user, password)) => (decode(user), Some(Secret::new(decode(password)))),
            None => (decode(userinfo), None),
        };
        let (host, port) = split_port(hostport)?;
        if host.is_empty() {
            return Err(DbUrlError::Shape);
        }
        Ok(Self {
            engine: engine.id.to_owned(),
            host: host.to_owned(),
            port: port.or(engine.port),
            user,
            password,
            database: decode(database.trim_end_matches('/')),
            path: String::new(),
            ssl_mode,
        })
    }
}

fn split_port(hostport: &str) -> Result<(&str, Option<u16>), DbUrlError> {
    // IPv6 주소는 대괄호 안의 콜론을 포트로 읽지 않는다.
    let colon = if hostport.starts_with('[') {
        hostport.find("]:").map(|i| i + 1)
    } else {
        hostport.rfind(':')
    };
    match colon {
        Some(i) => {
            let port = hostport[i + 1..].parse().map_err(|_| DbUrlError::Port)?;
            Ok((&hostport[..i], Some(port)))
        }
        None => Ok((hostport, None)),
    }
}

fn decode(text: &str) -> String {
    percent_decode_str(text).decode_utf8_lossy().into_owned()
}

fn tableplus_environment(environment: &str) -> Option<(&'static str, &'static str)> {
    match environment.to_ascii_lowercase().as_str() {
        "production" | "prod" => Some(("production", "F44336")),
        "staging" | "stage" => Some(("staging", "FF9800")),
        "development" | "dev" => Some(("development", "1F7A63")),
        "local" => Some(("local", "607D8B")),
        "testing" | "test" => Some(("testing", "9C27B0")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{DbConnection, DbUrlError, engine_named};
    use crate::model::Secret;

    #[test]
    fn builds_urls_with_escaped_credentials() {
        let db = DbConnection {
            engine: "postgres".into(),
            host: "db.example.test".into(),
            port: Some(5432),
            user: "app".into(),
            password: Some(Secret::new("p@ss:/word")),
            database: "main".into(),
            ssl_mode: "require".into(),
            ..DbConnection::default()
        };
        assert_eq!(
            db.url(true).expose(),
            "postgresql://app:p%40ss%3A%2Fword@db.example.test:5432/main?sslmode=require"
        );
        assert_eq!(
            db.url(false).expose(),
            "postgresql://app@db.example.test:5432/main?sslmode=require"
        );
        assert_eq!(
            db.tableplus_url("Shop DB", "prod").expose(),
            "postgresql://app:p%40ss%3A%2Fword@db.example.test:5432/main?sslmode=require&name=Shop%20DB&env=production&statusColor=F44336"
        );
    }

    #[test]
    fn parses_urls_back() -> Result<(), DbUrlError> {
        let db = DbConnection::parse_url("postgres://app:p%40ss@db.example.test/main?sslmode=verify-full")?;
        assert_eq!(db.engine, "postgres");
        assert_eq!(db.port, Some(5432));
        assert_eq!(db.password.as_ref().map(Secret::expose), Some("p@ss"));
        assert_eq!(db.database, "main");
        assert_eq!(db.ssl_mode, "verify-full");
        let redis = DbConnection::parse_url("rediss://:token@[::1]:6380")?;
        assert_eq!((redis.host.as_str(), redis.port), ("[::1]", Some(6380)));
        let file = DbConnection::parse_url("sqlite:///Users/me/app.db")?;
        assert_eq!(file.path, "/Users/me/app.db");
        assert_eq!(file.url(true).expose(), "sqlite:///Users/me/app.db");
        assert!(DbConnection::parse_url("nope://x").is_err());
        assert!(DbConnection::parse_url("postgres://h:port/x").is_err());
        assert!(!format!("{db:?}").contains("p@ss"));
        assert_eq!(engine_named("Supabase").map(|e| e.port), Some(Some(5432)));
        Ok(())
    }
}
