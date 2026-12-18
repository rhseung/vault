use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::model::Hlc;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "caller", rename_all = "kebab-case")]
pub enum Caller {
    Human,
    Agent { name: String },
}

#[derive(Debug, Clone)]
pub struct Env {
    pub now_ms: u64,
    pub device: String,
    pub hlc: Hlc,
    pub seed: [u8; 16],
    pub caller: Caller,
    pub approved: bool,
}

impl Env {
    pub fn fixed(caller: Caller) -> Self {
        Self {
            now_ms: 0,
            device: "test".into(),
            hlc: Hlc::new(0, 0, "test"),
            seed: [0; 16],
            caller,
            approved: false,
        }
    }

    // 한 동작이 아이템을 여럿 만들 때 쓴다. 같은 씨앗에서 번호마다 다른 ID가 나온다.
    pub fn derived_id(&self, n: u64) -> String {
        use sha2::Digest as _;
        let digest = sha2::Sha256::new()
            .chain_update(self.seed)
            .chain_update(n.to_le_bytes())
            .finalize();
        digest[..16].iter().fold(String::with_capacity(32), |mut hex, b| {
            let _ = write!(hex, "{b:02x}");
            hex
        })
    }

    pub fn fresh_id(&self) -> String {
        self.seed.iter().fold(String::with_capacity(32), |mut hex, b| {
            let _ = write!(hex, "{b:02x}");
            hex
        })
    }
}
