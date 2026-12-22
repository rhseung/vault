use std::fmt::{self, Write as _};

use serde::{Deserialize, Serialize};

use zeroize::Zeroizing;

use crate::model::Hlc;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "caller", rename_all = "kebab-case")]
pub enum Caller {
    Human,
    Agent { name: String },
}

// 키를 만드는 동작용 난수. seed는 항목 ID처럼 밖에 보이는 값을 만드는 데 쓰이므로 키에는 쓰지 않는다.
#[derive(Clone, Default)]
pub struct Entropy(Zeroizing<[u8; 32]>);

impl Entropy {
    pub fn new(bytes: [u8; 32]) -> Self {
        Self(Zeroizing::new(bytes))
    }

    pub fn bytes(&self) -> Option<&[u8; 32]> {
        // 호출자가 난수를 채우지 못했으면 0이 남는다. 그 값으로 키를 만들면 안 된다.
        (self.0.iter().any(|b| *b != 0)).then_some(&*self.0)
    }
}

impl fmt::Debug for Entropy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Entropy(***)")
    }
}

#[derive(Debug, Clone)]
pub struct Env {
    pub now_ms: u64,
    pub device: String,
    pub hlc: Hlc,
    pub seed: [u8; 16],
    pub entropy: Entropy,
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
            entropy: Entropy::default(),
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
