use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use vault_core::import::draft::{CustomValue, Draft};
use vault_core::model::Secret;
use zeroize::Zeroizing;

use crate::convert::{self, Address};
use crate::{Format, ImportError, Parsed, Source};

pub static FORMAT: Format = Format {
    id: "bitwarden",
    name: "Bitwarden, Vaultwarden (JSON)",
    guide: "Bitwarden 웹 금고나 데스크톱 앱 → 도구 → 금고 내보내기 → 형식 .json. 암호로 보호된 .json(암호화)도 열 수 있다. 계정 키로 암호화된 파일은 Bitwarden 밖에서 열 수 없으니 암호 보호를 고른다.",
    plaintext: true,
    detect,
    parse,
};

fn json(source: &Source<'_>) -> Option<Value> {
    serde_json::from_str(source.text()?).ok()
}

fn detect(source: &Source<'_>) -> bool {
    json(source).is_some_and(|v| {
        v.get("encrypted").is_some_and(Value::is_boolean)
            && (v.get("items").is_some() || v.get("data").is_some())
    })
}

fn parse(source: &Source<'_>) -> Result<Parsed, ImportError> {
    let value = json(source).ok_or(ImportError::NotThisFormat("Bitwarden JSON"))?;
    let export = if value.get("encrypted").and_then(Value::as_bool) == Some(true) {
        if value.get("passwordProtected").and_then(Value::as_bool) != Some(true) {
            return Err(ImportError::Encrypted(
                "it is locked with a Bitwarden account key; export again with a file password",
            ));
        }
        let password = source.password.ok_or(ImportError::NeedsPassword)?;
        let text = crypto::open(&value, password)?;
        serde_json::from_str(&text)
            .map_err(|_| ImportError::Malformed("the decrypted export is not JSON".into()))?
    } else {
        value
    };
    let folders: BTreeMap<&str, &str> = export
        .get("folders")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|f| Some((f.get("id")?.as_str()?, f.get("name")?.as_str()?)))
        .collect();
    let mut parsed = Parsed::default();
    for item in export
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let mut draft = convert_item(item);
        if let Some(folder) = item
            .get("folderId")
            .and_then(Value::as_str)
            .and_then(|id| folders.get(id))
        {
            draft.tags.push((*folder).to_owned());
        }
        parsed.items.push(draft);
    }
    Ok(parsed)
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn convert_item(item: &Value) -> Draft {
    let mut draft = Draft::login(text(item, "name"));
    draft.modified_ms = item
        .get("revisionDate")
        .and_then(Value::as_str)
        .and_then(convert::iso_ms);
    let notes = text(item, "notes");
    let (to, source) = match item.get("type").and_then(Value::as_u64) {
        Some(1) => ("login", "Login"),
        Some(2) => ("secure-note", "Secure note"),
        Some(3) => ("card", "Card"),
        Some(4) => ("identity", "Identity"),
        Some(5) => ("ssh-key", "SSH key"),
        _ => ("secure-note", "Other"),
    };
    draft.item_type = to.into();
    draft.source_type = Some(source.into());
    draft.set("notes", notes);
    match to {
        "login" => login(&mut draft, item.get("login").unwrap_or(&Value::Null)),
        "card" => card(&mut draft, item.get("card").unwrap_or(&Value::Null)),
        "identity" => identity(&mut draft, item.get("identity").unwrap_or(&Value::Null)),
        "ssh-key" => {
            let key = item.get("sshKey").unwrap_or(&Value::Null);
            draft.set("private-key", text(key, "privateKey"));
            draft.set("public-key", text(key, "publicKey"));
            draft.set("fingerprint", text(key, "keyFingerprint"));
        }
        _ => {}
    }
    for field in item.get("fields").and_then(Value::as_array).into_iter().flatten() {
        let (kind, concealed) = match field.get("type").and_then(Value::as_u64) {
            Some(1) => (None, true),
            Some(2) => (Some("boolean"), false),
            Some(3) => continue,
            _ => (None, false),
        };
        let value = field.get("value").map(|v| match v {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        });
        let value = value.unwrap_or_default();
        if !value.is_empty() {
            draft.custom.push(CustomValue {
                label: text(field, "name").to_owned(),
                value: Secret::new(value),
                kind: kind.map(str::to_owned),
                concealed,
                section: None,
            });
        }
    }
    for (index, old) in item
        .get("passwordHistory")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        let value = text(old, "password");
        if !value.is_empty() {
            draft.custom.push(CustomValue {
                label: format!("Previous password {}", index + 1),
                value: Secret::new(value),
                kind: None,
                concealed: true,
                section: Some("Password history".into()),
            });
        }
    }
    draft
}

fn login(draft: &mut Draft, login: &Value) {
    draft.set("username", text(login, "username"));
    draft.set("password", text(login, "password"));
    let totp = text(login, "totp");
    if !totp.is_empty() {
        let uri = if totp.starts_with("otpauth://") {
            totp.to_owned()
        } else {
            format!(
                "otpauth://totp/{}?secret={}",
                draft.title.replace(['/', '?', '&', '#', ' '], "_"),
                totp.replace(' ', "")
            )
        };
        draft.set("otp", &uri);
    }
    draft.urls = login
        .get("uris")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|u| text(u, "uri").to_owned())
        .filter(|u| !u.is_empty())
        .collect();
    if let Some(passkey) = login
        .get("fido2Credentials")
        .and_then(Value::as_array)
        .and_then(|p| p.first())
    {
        draft.set("passkey", &passkey_value(passkey));
    }
}

// Bitwarden의 패스키 ID는 UUID 문자열일 때가 있다. CXF처럼 바이트를 base64url로 둔다.
fn passkey_value(passkey: &Value) -> String {
    let id = text(passkey, "credentialId");
    let credential_id = if id.len() == 36 && id.matches('-').count() == 4 {
        let hex: String = id.chars().filter(|c| *c != '-').collect();
        let bytes: Vec<u8> = (0..16)
            .filter_map(|i| u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok())
            .collect();
        URL_SAFE_NO_PAD.encode(bytes)
    } else {
        id.to_owned()
    };
    json!({
        "credentialId": credential_id,
        "rpId": text(passkey, "rpId"),
        "username": text(passkey, "userName"),
        "userDisplayName": text(passkey, "userDisplayName"),
        "userHandle": text(passkey, "userHandle"),
        "key": text(passkey, "keyValue"),
    })
    .to_string()
}

fn card(draft: &mut Draft, card: &Value) {
    draft.set("holder", text(card, "cardholderName"));
    draft.set("number", text(card, "number"));
    draft.set("code", text(card, "code"));
    draft.set("issuer", text(card, "brand"));
    let (month, year) = (text(card, "expMonth"), text(card, "expYear"));
    if let (Ok(month), Ok(year)) = (month.parse::<u32>(), year.parse::<u32>()) {
        let year = if year < 100 { 2000 + year } else { year };
        draft.set("expiry", &format!("{year:04}-{month:02}"));
    }
}

fn identity(draft: &mut Draft, identity: &Value) {
    let given = [text(identity, "firstName"), text(identity, "middleName")]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    draft.set("name", &convert::name(&given, text(identity, "lastName")));
    draft.set("email", text(identity, "email"));
    draft.set("phone", text(identity, "phone"));
    let street = [
        text(identity, "address1"),
        text(identity, "address2"),
        text(identity, "address3"),
    ]
    .iter()
    .filter(|s| !s.is_empty())
    .copied()
    .collect::<Vec<_>>()
    .join("\n");
    draft.set(
        "address",
        &convert::address(&Address {
            street: &street,
            city: text(identity, "city"),
            region: text(identity, "state"),
            postal_code: text(identity, "postalCode"),
            country: text(identity, "country"),
        }),
    );
    for (key, label, concealed) in [
        ("company", "Company", false),
        ("username", "Username", false),
        ("ssn", "Social security number", true),
        ("passportNumber", "Passport number", true),
        ("licenseNumber", "License number", true),
    ] {
        draft.add(label, text(identity, key), concealed);
    }
}

mod crypto {
    use aes::Aes256;
    use base64::Engine as _;
    use cbc::cipher::{BlockModeDecrypt, KeyIvInit, block_padding::Pkcs7};
    use hkdf::Hkdf;
    use hmac::{Hmac, KeyInit, Mac};
    use sha2::{Digest, Sha256};

    use super::{STANDARD, Value, Zeroizing};
    use crate::ImportError;

    // 암호로 보호된 Bitwarden 내보내기: 암호와 salt로 KDF → HKDF-Expand로 enc·mac 키 → "2.iv|ct|mac" AES-256-CBC + HMAC-SHA256.
    pub fn open(export: &Value, password: &str) -> Result<String, ImportError> {
        let salt = export.get("salt").and_then(Value::as_str).ok_or_else(malformed)?;
        let iterations = export
            .get("kdfIterations")
            .and_then(Value::as_u64)
            .ok_or_else(malformed)?;
        let mut key = Zeroizing::new([0u8; 32]);
        match export.get("kdfType").and_then(Value::as_u64) {
            Some(0) => {
                let rounds = u32::try_from(iterations).map_err(|_| malformed())?;
                pbkdf2::pbkdf2_hmac::<Sha256>(
                    password.as_bytes(),
                    salt.as_bytes(),
                    rounds,
                    key.as_mut_slice(),
                );
            }
            Some(1) => {
                let memory = export
                    .get("kdfMemory")
                    .and_then(Value::as_u64)
                    .ok_or_else(malformed)?;
                let parallelism = export
                    .get("kdfParallelism")
                    .and_then(Value::as_u64)
                    .ok_or_else(malformed)?;
                let params = argon2::Params::new(
                    u32::try_from(memory * 1024).map_err(|_| malformed())?,
                    u32::try_from(iterations).map_err(|_| malformed())?,
                    u32::try_from(parallelism).map_err(|_| malformed())?,
                    Some(32),
                )
                .map_err(|_| malformed())?;
                let salt = Sha256::digest(salt.as_bytes());
                argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params)
                    .hash_password_into(password.as_bytes(), &salt, key.as_mut_slice())
                    .map_err(|_| malformed())?;
            }
            _ => return Err(malformed()),
        }
        let hkdf = Hkdf::<Sha256>::from_prk(key.as_slice()).map_err(|_| malformed())?;
        let mut enc = Zeroizing::new([0u8; 32]);
        let mut mac = Zeroizing::new([0u8; 32]);
        hkdf.expand(b"enc", enc.as_mut_slice()).map_err(|_| malformed())?;
        hkdf.expand(b"mac", mac.as_mut_slice()).map_err(|_| malformed())?;
        let check = export
            .get("encKeyValidation_DO_NOT_EDIT")
            .and_then(Value::as_str)
            .ok_or_else(malformed)?;
        decrypt(check, &enc, &mac)?;
        let data = export.get("data").and_then(Value::as_str).ok_or_else(malformed)?;
        let plain = decrypt(data, &enc, &mac)?;
        String::from_utf8(plain.to_vec()).map_err(|_| malformed())
    }

    fn decrypt(
        cipher_string: &str,
        enc: &[u8; 32],
        mac_key: &[u8; 32],
    ) -> Result<Zeroizing<Vec<u8>>, ImportError> {
        let body = cipher_string.strip_prefix("2.").ok_or_else(malformed)?;
        let mut parts = body.split('|');
        let mut next = || -> Result<Vec<u8>, ImportError> {
            STANDARD
                .decode(parts.next().ok_or_else(malformed)?)
                .map_err(|_| malformed())
        };
        let (iv, data, tag) = (next()?, next()?, next()?);
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(mac_key).map_err(|_| malformed())?;
        mac.update(&iv);
        mac.update(&data);
        mac.verify_slice(&tag).map_err(|_| ImportError::WrongPassword)?;
        let decryptor = cbc::Decryptor::<Aes256>::new_from_slices(enc, &iv).map_err(|_| malformed())?;
        decryptor
            .decrypt_padded_vec::<Pkcs7>(&data)
            .map(Zeroizing::new)
            .map_err(|_| ImportError::WrongPassword)
    }

    fn malformed() -> ImportError {
        ImportError::Malformed("the encrypted export is missing its key settings".into())
    }

    #[cfg(test)]
    pub mod seal {
        use aes::Aes256;
        use cbc::cipher::{BlockModeEncrypt, KeyIvInit, block_padding::Pkcs7};
        use hkdf::Hkdf;
        use hmac::{Hmac, KeyInit, Mac};
        use serde_json::{Value, json};
        use sha2::Sha256;

        use super::STANDARD;
        use base64::Engine as _;

        fn cipher(plain: &[u8], enc: &[u8; 32], mac_key: &[u8; 32]) -> String {
            let iv = [7u8; 16];
            let data = cbc::Encryptor::<Aes256>::new_from_slices(enc, &iv)
                .map_or_default(|e| e.encrypt_padded_vec::<Pkcs7>(plain));
            let mut mac =
                <Hmac<Sha256> as KeyInit>::new_from_slice(mac_key).unwrap_or_else(|_| unreachable!());
            mac.update(&iv);
            mac.update(&data);
            let tag = mac.finalize().into_bytes();
            format!(
                "2.{}|{}|{}",
                STANDARD.encode(iv),
                STANDARD.encode(data),
                STANDARD.encode(tag)
            )
        }

        pub fn export(inner: &Value, password: &str) -> Value {
            let salt = "c2FsdHNhbHQ=";
            let mut key = [0u8; 32];
            pbkdf2::pbkdf2_hmac::<Sha256>(password.as_bytes(), salt.as_bytes(), 1000, &mut key);
            let hkdf = Hkdf::<Sha256>::from_prk(&key).unwrap_or_else(|_| unreachable!());
            let (mut enc, mut mac) = ([0u8; 32], [0u8; 32]);
            let _ = hkdf.expand(b"enc", &mut enc);
            let _ = hkdf.expand(b"mac", &mut mac);
            json!({
                "encrypted": true, "passwordProtected": true, "salt": salt, "kdfType": 0, "kdfIterations": 1000,
                "encKeyValidation_DO_NOT_EDIT": cipher(b"check", &enc, &mac),
                "data": cipher(inner.to_string().as_bytes(), &enc, &mac),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::{ImportError, Source};

    fn export() -> serde_json::Value {
        json!({
            "encrypted": false,
            "folders": [{ "id": "f1", "name": "Work" }],
            "items": [
                { "type": 1, "name": "GitHub", "folderId": "f1", "notes": "n", "revisionDate": "2024-02-29T12:00:00.000Z",
                  "login": { "username": "octo", "password": "pw", "totp": "JBSWY3DPEHPK3PXP", "uris": [{ "uri": "https://github.com" }],
                             "fido2Credentials": [{ "credentialId": "f0e1d2c3-b4a5-9687-7869-5a4b3c2d1e0f", "rpId": "github.com", "userName": "octo", "keyValue": "AAA", "userHandle": "BBB" }] },
                  "fields": [{ "name": "PIN", "value": "1234", "type": 1 }, { "name": "linked", "value": null, "type": 3 }],
                  "passwordHistory": [{ "password": "old", "lastUsedDate": "2020-01-01T00:00:00Z" }] },
                { "type": 3, "name": "Visa", "card": { "cardholderName": "Hyunseung Ryu", "number": "4111111111111111", "expMonth": "3", "expYear": "2027", "code": "123", "brand": "Visa" } },
                { "type": 4, "name": "Me", "identity": { "firstName": "현승", "lastName": "류", "email": "me@example.test", "address1": "첨단과기로 123", "postalCode": "61005", "country": "KR", "passportNumber": "M1234" } },
                { "type": 5, "name": "Deploy key", "sshKey": { "privateKey": "-----BEGIN OPENSSH PRIVATE KEY-----", "publicKey": "ssh-ed25519 AAAA", "keyFingerprint": "SHA256:x" } },
                { "type": 2, "name": "Note", "notes": "hello", "secureNote": { "type": 0 } }
            ]
        })
    }

    #[test]
    fn reads_plain_exports() {
        let text = export().to_string();
        let source = Source {
            name: "bitwarden.json",
            bytes: text.as_bytes(),
            password: None,
        };
        assert!((super::FORMAT.detect)(&source));
        let parsed = (super::FORMAT.parse)(&source).unwrap_or_default();
        let field = |i: usize, id: &str| {
            parsed.items[i]
                .fields
                .get(id)
                .map_or_default(|v| v.expose().to_owned())
        };
        assert_eq!(parsed.items.len(), 5);
        assert_eq!(field(0, "password"), "pw");
        assert!(field(0, "otp").starts_with("otpauth://totp/GitHub?secret="));
        assert!(field(0, "passkey").contains("\"credentialId\":\"8OHSw7Sllod4aVpLPC0eDw\""));
        assert_eq!(parsed.items[0].tags, ["Work"]);
        assert_eq!(parsed.items[0].modified_ms, Some(1_709_208_000_000));
        assert_eq!(parsed.items[0].custom.len(), 2);
        assert_eq!(field(1, "expiry"), "2027-03");
        assert!(field(2, "name").contains("\"given\":\"현승\""));
        assert!(field(2, "address").contains("첨단과기로"));
        assert_eq!(field(3, "public-key"), "ssh-ed25519 AAAA");
        assert_eq!(parsed.items[4].item_type, "secure-note");
    }

    #[test]
    fn opens_password_protected_exports() {
        let sealed = super::crypto::seal::export(&export(), "correct horse").to_string();
        let source = Source {
            name: "bitwarden_encrypted.json",
            bytes: sealed.as_bytes(),
            password: None,
        };
        assert!((super::FORMAT.detect)(&source));
        assert_eq!(
            (super::FORMAT.parse)(&source).err(),
            Some(ImportError::NeedsPassword)
        );
        let wrong = Source {
            password: Some("nope"),
            ..source
        };
        assert_eq!(
            (super::FORMAT.parse)(&wrong).err(),
            Some(ImportError::WrongPassword)
        );
        let right = Source {
            password: Some("correct horse"),
            ..source
        };
        assert_eq!((super::FORMAT.parse)(&right).map(|p| p.items.len()).ok(), Some(5));
        let locked =
            json!({ "encrypted": true, "encKeyValidation_DO_NOT_EDIT": "x", "data": "y" }).to_string();
        let account = Source {
            name: "b.json",
            bytes: locked.as_bytes(),
            password: Some("x"),
        };
        assert!(matches!(
            (super::FORMAT.parse)(&account),
            Err(ImportError::Encrypted(_))
        ));
    }
}
