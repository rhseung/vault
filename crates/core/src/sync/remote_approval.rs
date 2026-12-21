use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signature, Signer as _, SigningKey, Verifier as _, VerifyingKey};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::crypto::VaultKey;
use crate::model::{Device, DeviceKind};
use crate::sync::record::RecordError;

// 아이폰과 워치가 쓴 답이 이 시간보다 오래됐거나 앞서 있으면 받지 않는다. CloudKit 푸시 지연(수 초)을 넉넉히 덮는다.
pub const MAX_AGE_MS: u64 = 10 * 60 * 1000;
const MAX_SKEW_MS: u64 = 60 * 1000;
const DOMAIN: &str = "vault-approval-v1";

// 맥이 CloudKit Approval 레코드로 올리는 것. 값은 없고 승인 창에 보일 이름만 있다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalRecord {
    pub id: String,
    pub kind: String,
    pub agent: Option<String>,
    pub summary: serde_json::Map<String, serde_json::Value>,
    pub at_ms: u64,
    pub mac: String,
}

impl ApprovalRecord {
    // 요약에 항목 제목이 들어갈 수 있어 금고 키로 봉인해 올린다.
    pub fn seal<R: rand_core::TryCryptoRng + ?Sized>(
        &self,
        vault: &str,
        vault_key: &VaultKey,
        rng: &mut R,
    ) -> Result<Vec<u8>, RecordError> {
        let plaintext =
            Zeroizing::new(serde_json::to_vec(self).map_err(|_| crate::model::ItemCodecError::Encode)?);
        Ok(vault_key.seal_approval(vault, &self.id, &plaintext, rng)?)
    }

    pub fn open(vault: &str, id: &str, vault_key: &VaultKey, sealed: &[u8]) -> Result<Self, RecordError> {
        let plaintext = vault_key.open_approval(vault, id, sealed)?;
        let record: Self =
            serde_json::from_slice(&plaintext).map_err(|_| crate::model::ItemCodecError::Decode)?;
        if record.id != id {
            return Err(RecordError::Mismatch);
        }
        Ok(record)
    }
}

// 아이폰·워치가 쓰는 응답 레코드.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteAnswer {
    pub id: String,
    pub approve: bool,
    #[serde(default = "once")]
    pub scope: String,
    #[serde(default, rename = "for")]
    pub duration: Option<String>,
    pub device: String,
    pub decided_ms: u64,
    pub signature: String,
}

fn once() -> String {
    "once".into()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approver {
    pub device: String,
    pub name: String,
    pub key: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteError {
    UnknownDevice,
    Stale,
    BadSignature,
}

impl fmt::Display for RemoteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnknownDevice => "the answer came from a device that cannot approve",
            Self::Stale => "the answer is too old or from the future",
            Self::BadSignature => "the answer's signature does not match the device",
        })
    }
}

// 서명은 승인 id, 답, 범위, 기간, 기기, 시각을 모두 묶는다. 다른 요청이나 다른 답으로 옮겨 붙일 수 없다.
pub fn message(
    id: &str,
    approve: bool,
    scope: &str,
    duration: Option<&str>,
    device: &str,
    decided_ms: u64,
) -> Vec<u8> {
    format!(
        "{DOMAIN}\n{id}\n{}\n{scope}\n{}\n{device}\n{decided_ms}",
        if approve { "approve" } else { "deny" },
        duration.unwrap_or("")
    )
    .into_bytes()
}

impl RemoteAnswer {
    fn message(&self) -> Vec<u8> {
        message(
            &self.id,
            self.approve,
            &self.scope,
            self.duration.as_deref(),
            &self.device,
            self.decided_ms,
        )
    }

    pub fn sign(
        id: &str,
        approve: bool,
        scope: &str,
        duration: Option<&str>,
        device: &str,
        decided_ms: u64,
        secret: &[u8; 32],
    ) -> Self {
        let key = SigningKey::from_bytes(secret);
        let signature = key.sign(&message(id, approve, scope, duration, device, decided_ms));
        Self {
            id: id.to_owned(),
            approve,
            scope: scope.to_owned(),
            duration: duration.map(str::to_owned),
            device: device.to_owned(),
            decided_ms,
            signature: STANDARD.encode(signature.to_bytes()),
        }
    }

    pub fn verify<'a>(&self, approvers: &'a [Approver], now_ms: u64) -> Result<&'a Approver, RemoteError> {
        let approver = approvers
            .iter()
            .find(|a| a.device == self.device)
            .ok_or(RemoteError::UnknownDevice)?;
        if self.decided_ms + MAX_AGE_MS < now_ms || self.decided_ms > now_ms + MAX_SKEW_MS {
            return Err(RemoteError::Stale);
        }
        let bytes: [u8; 64] = STANDARD
            .decode(&self.signature)
            .ok()
            .and_then(|b| b.try_into().ok())
            .ok_or(RemoteError::BadSignature)?;
        let key = VerifyingKey::from_bytes(&approver.key).map_err(|_| RemoteError::BadSignature)?;
        key.verify(&self.message(), &Signature::from_bytes(&bytes))
            .map_err(|_| RemoteError::BadSignature)?;
        Ok(approver)
    }
}

// 서명 키를 올린 아이폰, 아이패드, 워치만 원격으로 승인한다. 맥과 CLI는 자기 화면에서 승인한다.
pub fn approvers<'a>(devices: impl Iterator<Item = &'a Device>) -> Vec<Approver> {
    devices
        .filter(|d| matches!(d.kind, DeviceKind::Iphone | DeviceKind::Ipad | DeviceKind::Watch))
        .filter_map(|d| {
            let key: [u8; 32] = d.signing_key.clone().try_into().ok()?;
            Some(Approver {
                device: d.id.clone(),
                name: d.name.clone(),
                key,
            })
        })
        .collect()
}

// 기기 서명 키. 비밀 반쪽은 그 기기의 키체인에만 둔다.
pub fn device_key(entropy: &[u8; 32]) -> (Zeroizing<[u8; 32]>, [u8; 32]) {
    let key = SigningKey::from_bytes(entropy);
    (Zeroizing::new(key.to_bytes()), key.verifying_key().to_bytes())
}

#[cfg(test)]
mod tests {
    use super::{Approver, RemoteAnswer, RemoteError, approvers, device_key};
    use crate::model::{Device, DeviceKind};

    const NOW: u64 = 1_800_000_000_000;

    fn phone() -> (Zeroizing32, Approver) {
        let (secret, public) = device_key(&[7; 32]);
        (
            secret,
            Approver {
                device: "phone".into(),
                name: "iPhone".into(),
                key: public,
            },
        )
    }

    type Zeroizing32 = zeroize::Zeroizing<[u8; 32]>;

    #[test]
    fn a_signed_answer_verifies_once_bound_to_its_request() -> Result<(), RemoteError> {
        let (secret, approver) = phone();
        let answer = RemoteAnswer::sign("abc", true, "grant", Some("30d"), "phone", NOW, &secret);
        let list = [approver];
        assert_eq!(answer.verify(&list, NOW + 1000)?.name, "iPhone");

        for tampered in [
            RemoteAnswer {
                id: "other".into(),
                ..answer.clone()
            },
            RemoteAnswer {
                approve: false,
                ..answer.clone()
            },
            RemoteAnswer {
                scope: "once".into(),
                ..answer.clone()
            },
            RemoteAnswer {
                duration: Some("until-revoked".into()),
                ..answer.clone()
            },
            RemoteAnswer {
                decided_ms: NOW + 1,
                ..answer.clone()
            },
        ] {
            assert_eq!(tampered.verify(&list, NOW), Err(RemoteError::BadSignature));
        }
        Ok(())
    }

    #[test]
    fn refuses_strangers_and_old_answers() {
        let (secret, approver) = phone();
        let list = [approver];
        let other = RemoteAnswer::sign("abc", true, "once", None, "watch", NOW, &secret);
        assert_eq!(other.verify(&list, NOW), Err(RemoteError::UnknownDevice));
        let answer = RemoteAnswer::sign("abc", true, "once", None, "phone", NOW, &secret);
        assert_eq!(
            answer.verify(&list, NOW + super::MAX_AGE_MS + 1),
            Err(RemoteError::Stale)
        );
        assert_eq!(answer.verify(&list, NOW - 5 * 60 * 1000), Err(RemoteError::Stale));
        let (forged, _) = device_key(&[9; 32]);
        let forged = RemoteAnswer::sign("abc", true, "once", None, "phone", NOW, &forged);
        assert_eq!(forged.verify(&list, NOW), Err(RemoteError::BadSignature));
        let garbage = RemoteAnswer {
            signature: "not base64!".into(),
            ..answer
        };
        assert_eq!(garbage.verify(&list, NOW), Err(RemoteError::BadSignature));
    }

    #[test]
    fn approval_records_are_sealed_to_their_id() -> Result<(), crate::sync::record::RecordError> {
        let mut rng = crate::crypto::test_rng::Counter::default();
        let key = crate::crypto::VaultKey::generate(&mut rng)?;
        let record = super::ApprovalRecord {
            id: "abc".into(),
            kind: "op".into(),
            agent: Some("claude-code".into()),
            summary: serde_json::Map::from_iter([("title".to_owned(), serde_json::json!("GitHub"))]),
            at_ms: 1,
            mac: "mac".into(),
        };
        let sealed = record.seal("personal", &key, &mut rng)?;
        assert!(!sealed.windows(6).any(|w| w == b"GitHub"));
        assert_eq!(
            super::ApprovalRecord::open("personal", "abc", &key, &sealed)?,
            record
        );
        assert!(super::ApprovalRecord::open("personal", "abd", &key, &sealed).is_err());
        Ok(())
    }

    #[test]
    fn only_phones_and_watches_with_keys_approve() {
        let device = |id: &str, kind, key: Vec<u8>| Device {
            id: id.into(),
            name: id.into(),
            kind,
            signing_key: key,
            added_ms: 0,
            seen_ms: 0,
        };
        let devices = [
            device("mac", DeviceKind::Mac, vec![1; 32]),
            device("phone", DeviceKind::Iphone, vec![1; 32]),
            device("watch", DeviceKind::Watch, vec![2; 32]),
            device("old-phone", DeviceKind::Iphone, Vec::new()),
        ];
        let ids: Vec<String> = approvers(devices.iter()).into_iter().map(|a| a.device).collect();
        assert_eq!(ids, ["phone", "watch"]);
    }
}
