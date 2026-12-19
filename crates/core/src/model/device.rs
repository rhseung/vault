use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum DeviceKind {
    Mac,
    Iphone,
    Ipad,
    Watch,
    Cli,
}

// 기기 목록과 승인에 쓰는 기기 정보. 레코드는 금고 키로 봉인해 CloudKit에 둔다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    // Ed25519 서명 공개키. 기기 승인(5.5)에서 이 기기가 보낸 요청을 확인한다.
    #[serde(default, with = "serde_bytes_b64")]
    pub signing_key: Vec<u8>,
    pub added_ms: u64,
    pub seen_ms: u64,
}

mod serde_bytes_b64 {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(deserializer)?;
        STANDARD.decode(text).map_err(serde::de::Error::custom)
    }
}
