use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use ring::rand::SystemRandom;
use ring::signature::{RSA_PKCS1_SHA256, RsaKeyPair};
use serde_json::{Value, json};
use vault_core::model::Secret;
use zeroize::Zeroizing;

use super::{Lease, Minted, RuntimeError, http, now_ms, plugin_error};

// 설치 토큰은 GitHub가 한 시간으로 고정한다.
const TOKEN_TTL_MS: u64 = 60 * 60 * 1000;

pub struct GithubApp {
    name: String,
    api: String,
    app_id: String,
    installation_id: String,
    key: RsaKeyPair,
    body: Option<Value>,
}

fn id(config: &Value, key: &str, name: &str) -> Result<String, RuntimeError> {
    match config.get(key) {
        Some(Value::Number(n)) => Ok(n.to_string()),
        Some(Value::String(s)) if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) => Ok(s.clone()),
        _ => Err(plugin_error(format!("lease `{name}` needs a numeric {key}"))),
    }
}

// GitHub가 내려주는 키는 PKCS#1("RSA PRIVATE KEY")이고, 다시 저장한 키는 PKCS#8일 수 있다.
fn key_pair(pem: &str, name: &str) -> Result<RsaKeyPair, RuntimeError> {
    let bad = || plugin_error(format!("lease `{name}`: private_key is not an RSA PEM key"));
    let pkcs1 = pem.contains("BEGIN RSA PRIVATE KEY");
    let body: Zeroizing<String> = Zeroizing::new(
        pem.lines()
            .filter(|line| !line.starts_with("-----"))
            .map(str::trim)
            .collect(),
    );
    let der = Zeroizing::new(STANDARD.decode(body.as_bytes()).map_err(|_| bad())?);
    if pkcs1 {
        RsaKeyPair::from_der(&der).map_err(|_| bad())
    } else {
        RsaKeyPair::from_pkcs8(&der).map_err(|_| bad())
    }
}

impl GithubApp {
    pub fn new(name: &str, config: &Value) -> Result<Self, RuntimeError> {
        let pem = config
            .get("private_key")
            .and_then(Value::as_str)
            .ok_or_else(|| plugin_error(format!("lease `{name}` needs private_key")))?;
        let mut body = serde_json::Map::new();
        for key in ["repositories", "repository_ids", "permissions"] {
            if let Some(value) = config.get(key) {
                body.insert(key.to_owned(), value.clone());
            }
        }
        let api = config
            .get("api")
            .and_then(Value::as_str)
            .unwrap_or("https://api.github.com")
            .trim_end_matches('/')
            .to_owned();
        if !api.starts_with("https://") {
            return Err(plugin_error(format!("lease `{name}`: api must be https")));
        }
        Ok(Self {
            name: name.to_owned(),
            api,
            app_id: id(config, "app_id", name)?,
            installation_id: id(config, "installation_id", name)?,
            key: key_pair(pem, name)?,
            body: (!body.is_empty()).then_some(Value::Object(body)),
        })
    }

    // 시계가 조금 틀린 기기를 위해 발급 시각을 1분 당기고, GitHub 상한인 10분보다 짧게 둔다.
    fn jwt(&self) -> Result<Zeroizing<String>, RuntimeError> {
        let now = now_ms() / 1000;
        let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"RS256","typ":"JWT"}"#);
        let claims = URL_SAFE_NO_PAD.encode(
            json!({ "iat": now.saturating_sub(60), "exp": now + 540, "iss": self.app_id }).to_string(),
        );
        let message = format!("{header}.{claims}");
        let mut signature = vec![0; self.key.public().modulus_len()];
        self.key
            .sign(
                &RSA_PKCS1_SHA256,
                &SystemRandom::new(),
                message.as_bytes(),
                &mut signature,
            )
            .map_err(|_| plugin_error(format!("lease `{}`: could not sign", self.name)))?;
        Ok(Zeroizing::new(format!(
            "{message}.{}",
            URL_SAFE_NO_PAD.encode(signature)
        )))
    }
}

const ACCEPT: (&str, &str) = ("Accept", "application/vnd.github+json");
const VERSION: (&str, &str) = ("X-GitHub-Api-Version", "2022-11-28");
const AGENT: (&str, &str) = ("User-Agent", "vault-cli");

impl Lease for GithubApp {
    fn mint(&self) -> Result<Minted, RuntimeError> {
        let jwt = self.jwt()?;
        let bearer = Zeroizing::new(format!("Bearer {}", jwt.as_str()));
        let url = format!(
            "{}/app/installations/{}/access_tokens",
            self.api, self.installation_id
        );
        let (status, body) = http(
            "POST",
            &url,
            &[
                ACCEPT,
                VERSION,
                AGENT,
                ("Authorization", &bearer),
                ("Content-Type", "application/json"),
            ],
            self.body.as_ref().map(Value::to_string),
        )?;
        if status != 201 {
            return Err(plugin_error(format!(
                "lease `{}`: GitHub answered {status}",
                self.name
            )));
        }
        let out: Value = serde_json::from_str(&body).map_err(|_| plugin_error("GitHub returned no JSON"))?;
        let token = out
            .get("token")
            .and_then(Value::as_str)
            .ok_or_else(|| plugin_error(format!("lease `{}`: GitHub returned no token", self.name)))?;
        Ok(Minted {
            value: Secret::new(token),
            id: None,
            expires_ms: Some(now_ms().saturating_add(TOKEN_TTL_MS)),
            handle: Zeroizing::new(String::new()),
        })
    }

    fn renew(&self, _: &Minted) -> Result<Option<u64>, RuntimeError> {
        Ok(None)
    }

    fn revoke(&self, minted: &Minted) -> Result<(), RuntimeError> {
        let bearer = Zeroizing::new(format!("Bearer {}", minted.value.expose()));
        let (status, _) = http(
            "DELETE",
            &format!("{}/installation/token", self.api),
            &[ACCEPT, VERSION, AGENT, ("Authorization", &bearer)],
            None,
        )?;
        // 401은 이미 만료되었거나 회수된 토큰이다.
        if status == 204 || status == 401 {
            Ok(())
        } else {
            Err(plugin_error(format!(
                "lease `{}`: revoke answered {status}",
                self.name
            )))
        }
    }
}
