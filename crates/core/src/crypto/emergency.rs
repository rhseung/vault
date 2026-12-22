use super::{AccountKeys, AccountPublicKeys, CryptoError};

const REQUEST_INFO: &str = "vault/v1/emergency-request";
const DENIAL_INFO: &str = "vault/v1/emergency-denial";
const HOUR_MS: u64 = 60 * 60 * 1000;

// 비상 접근(product.md 8절). 서버가 없으므로 대기 시간을 세고 금고 키를 넘기는 것은 주인의 기기다.
// 요청과 거절은 공유 존에 쓰는 레코드라, 존에 쓸 수 있는 다른 참여자가 꾸며 넣지 못하게 각자 서명한다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmergencyStatus {
    Idle,
    Waiting { release_at_ms: u64 },
    Due,
    Denied,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmergencyRequest {
    pub requested_at_ms: u64,
    pub denied_at_ms: Option<u64>,
}

impl EmergencyRequest {
    // 거절은 그 요청 뒤에 한 것만 센다. 옛 요청을 거절한 기록이 새 요청을 막지 않게 한다.
    #[must_use]
    pub fn status(request: Option<Self>, wait_hours: u32, now_ms: u64) -> EmergencyStatus {
        let Some(request) = request else {
            return EmergencyStatus::Idle;
        };
        if request
            .denied_at_ms
            .is_some_and(|denied| denied >= request.requested_at_ms)
        {
            return EmergencyStatus::Denied;
        }
        let release_at_ms = request
            .requested_at_ms
            .saturating_add(u64::from(wait_hours).saturating_mul(HOUR_MS));
        if now_ms >= release_at_ms {
            EmergencyStatus::Due
        } else {
            EmergencyStatus::Waiting { release_at_ms }
        }
    }
}

#[must_use]
pub fn sign_emergency_request(zone: &str, requested_at_ms: u64, contact: &AccountKeys) -> [u8; 64] {
    contact.sign(&message(REQUEST_INFO, zone, requested_at_ms))
}

/// # Errors
/// The signature is not the contact's.
pub fn verify_emergency_request(
    zone: &str,
    requested_at_ms: u64,
    signature: &[u8; 64],
    contact: &AccountPublicKeys,
) -> Result<(), CryptoError> {
    contact.verify(&message(REQUEST_INFO, zone, requested_at_ms), signature)
}

#[must_use]
pub fn sign_emergency_denial(zone: &str, denied_at_ms: u64, owner: &AccountKeys) -> [u8; 64] {
    owner.sign(&message(DENIAL_INFO, zone, denied_at_ms))
}

/// # Errors
/// The signature is not the owner's.
pub fn verify_emergency_denial(
    zone: &str,
    denied_at_ms: u64,
    signature: &[u8; 64],
    owner: &AccountPublicKeys,
) -> Result<(), CryptoError> {
    owner.verify(&message(DENIAL_INFO, zone, denied_at_ms), signature)
}

fn message(info: &str, zone: &str, at_ms: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(info.len() + 1 + zone.len() + 1 + 8);
    out.extend_from_slice(info.as_bytes());
    out.push(0);
    out.extend_from_slice(zone.as_bytes());
    out.push(0);
    out.extend_from_slice(&at_ms.to_be_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::{
        EmergencyRequest, EmergencyStatus, HOUR_MS, sign_emergency_denial, sign_emergency_request,
        verify_emergency_denial, verify_emergency_request,
    };
    use crate::crypto::test_rng::Counter;
    use crate::crypto::{AccountKeys, CryptoError};

    const ASKED: u64 = 1_000_000;

    #[test]
    fn waits_then_releases() {
        let asked = Some(EmergencyRequest {
            requested_at_ms: ASKED,
            denied_at_ms: None,
        });
        assert_eq!(EmergencyRequest::status(None, 48, ASKED), EmergencyStatus::Idle);
        assert_eq!(
            EmergencyRequest::status(asked, 48, ASKED + HOUR_MS),
            EmergencyStatus::Waiting {
                release_at_ms: ASKED + 48 * HOUR_MS
            }
        );
        assert_eq!(
            EmergencyRequest::status(asked, 48, ASKED + 48 * HOUR_MS),
            EmergencyStatus::Due
        );
    }

    #[test]
    fn only_a_later_denial_blocks() {
        let denied = Some(EmergencyRequest {
            requested_at_ms: ASKED,
            denied_at_ms: Some(ASKED + 1),
        });
        let stale = Some(EmergencyRequest {
            requested_at_ms: ASKED,
            denied_at_ms: Some(ASKED - 1),
        });
        assert_eq!(
            EmergencyRequest::status(denied, 1, ASKED + 10 * HOUR_MS),
            EmergencyStatus::Denied
        );
        assert_eq!(
            EmergencyRequest::status(stale, 1, ASKED + 10 * HOUR_MS),
            EmergencyStatus::Due
        );
    }

    #[test]
    fn signatures_bind_the_zone_time_and_signer() -> Result<(), CryptoError> {
        let mut rng = Counter::default();
        let contact = AccountKeys::generate(&mut rng)?;
        let owner = AccountKeys::generate(&mut rng)?;
        let request = sign_emergency_request("emergency-a", ASKED, &contact);
        verify_emergency_request("emergency-a", ASKED, &request, &contact.public())?;
        assert!(verify_emergency_request("emergency-b", ASKED, &request, &contact.public()).is_err());
        assert!(verify_emergency_request("emergency-a", ASKED - 1, &request, &contact.public()).is_err());
        assert!(verify_emergency_request("emergency-a", ASKED, &request, &owner.public()).is_err());
        let denial = sign_emergency_denial("emergency-a", ASKED, &owner);
        verify_emergency_denial("emergency-a", ASKED, &denial, &owner.public())?;
        assert!(verify_emergency_denial("emergency-a", ASKED, &request, &contact.public()).is_err());
        Ok(())
    }
}
