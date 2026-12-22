use vault_core::crypto::{
    EmergencyRequest, EmergencyStatus, sign_emergency_denial, sign_emergency_request,
    verify_emergency_denial, verify_emergency_request,
};

use crate::share::{PublicKeys, public_keys};
use crate::{Core, CoreError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum EmergencyState {
    Idle,
    Waiting { release_at_ms: u64 },
    Due,
    Denied,
}

impl Core {
    fn with_account<T>(&self, f: impl FnOnce(&vault_core::crypto::AccountKeys) -> T) -> Result<T, CoreError> {
        let keys = self.keys.lock().map_err(|_| CoreError::Poisoned)?;
        Ok(f(&keys.as_ref().ok_or(CoreError::Locked)?.account))
    }
}

#[uniffi::export]
impl Core {
    /// The contact's signature over an access request written to the emergency zone.
    ///
    /// # Errors
    /// Locked.
    pub fn sign_emergency_request(&self, zone: &str, requested_at_ms: u64) -> Result<Vec<u8>, CoreError> {
        self.with_account(|account| sign_emergency_request(zone, requested_at_ms, account).to_vec())
    }

    /// The owner's signature over a denial.
    ///
    /// # Errors
    /// Locked.
    pub fn sign_emergency_denial(&self, zone: &str, denied_at_ms: u64) -> Result<Vec<u8>, CoreError> {
        self.with_account(|account| sign_emergency_denial(zone, denied_at_ms, account).to_vec())
    }
}

#[uniffi::export]
#[must_use]
pub fn emergency_request_is_valid(
    zone: &str,
    requested_at_ms: u64,
    signature: &[u8],
    contact: &PublicKeys,
) -> bool {
    let (Ok(signature), Ok(contact)) = (<[u8; 64]>::try_from(signature), public_keys(contact)) else {
        return false;
    };
    verify_emergency_request(zone, requested_at_ms, &signature, &contact).is_ok()
}

#[uniffi::export]
#[must_use]
pub fn emergency_denial_is_valid(
    zone: &str,
    denied_at_ms: u64,
    signature: &[u8],
    owner: &PublicKeys,
) -> bool {
    let (Ok(signature), Ok(owner)) = (<[u8; 64]>::try_from(signature), public_keys(owner)) else {
        return false;
    };
    verify_emergency_denial(zone, denied_at_ms, &signature, &owner).is_ok()
}

/// Where a request stands. Pass only a request and a denial whose signatures checked out.
#[uniffi::export]
#[must_use]
pub fn emergency_state(
    requested_at_ms: Option<u64>,
    denied_at_ms: Option<u64>,
    wait_hours: u32,
    now_ms: u64,
) -> EmergencyState {
    let request = requested_at_ms.map(|requested_at_ms| EmergencyRequest {
        requested_at_ms,
        denied_at_ms,
    });
    match EmergencyRequest::status(request, wait_hours, now_ms) {
        EmergencyStatus::Idle => EmergencyState::Idle,
        EmergencyStatus::Waiting { release_at_ms } => EmergencyState::Waiting { release_at_ms },
        EmergencyStatus::Due => EmergencyState::Due,
        EmergencyStatus::Denied => EmergencyState::Denied,
    }
}

#[cfg(test)]
mod tests {
    use super::{EmergencyState, emergency_denial_is_valid, emergency_request_is_valid, emergency_state};
    use crate::{Core, CoreError};

    #[test]
    fn a_signed_request_checks_out_only_for_its_signer() -> Result<(), CoreError> {
        let contact = Core::new();
        contact.create_account(&[9; 32], "contact")?;
        let owner = Core::new();
        owner.create_account(&[9; 32], "owner")?;
        let signature = contact.sign_emergency_request("emergency-a", 5)?;
        let contact_keys = contact.identity()?.keys;
        let owner_keys = owner.identity()?.keys;
        assert!(emergency_request_is_valid(
            "emergency-a",
            5,
            &signature,
            &contact_keys
        ));
        assert!(!emergency_request_is_valid(
            "emergency-a",
            5,
            &signature,
            &owner_keys
        ));
        let denial = owner.sign_emergency_denial("emergency-a", 6)?;
        assert!(emergency_denial_is_valid("emergency-a", 6, &denial, &owner_keys));
        assert_eq!(emergency_state(Some(5), Some(6), 24, 10), EmergencyState::Denied);
        Ok(())
    }
}
