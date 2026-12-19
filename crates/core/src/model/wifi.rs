// Wi-Fi 접속 QR(`WIFI:T:WPA;S:<SSID>;P:<암호>;H:true;;`). iPhone 카메라와 Android가 읽는 형식이다.
// 보안 방식은 CXF networkSecurityType 값으로 저장한다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiNetwork {
    pub ssid: String,
    pub password: String,
    pub security: String,
    pub hidden: bool,
}

pub const SECURITY_TYPES: [&str; 5] = [
    "unsecured",
    "wep",
    "wpa-personal",
    "wpa2-personal",
    "wpa3-personal",
];

impl WifiNetwork {
    pub fn parse_qr(payload: &str) -> Option<Self> {
        let body = payload
            .trim()
            .strip_prefix("WIFI:")
            .or_else(|| payload.trim().strip_prefix("wifi:"))?;
        let mut network = Self {
            ssid: String::new(),
            password: String::new(),
            security: "wpa2-personal".into(),
            hidden: false,
        };
        let mut kind = String::new();
        for (key, value) in fields(body) {
            match key.as_str() {
                "S" => network.ssid = value,
                "P" => network.password = value,
                "T" => kind = value,
                "H" => network.hidden = value.eq_ignore_ascii_case("true"),
                _ => {}
            }
        }
        if network.ssid.is_empty() {
            return None;
        }
        network.security = match kind.to_ascii_uppercase().as_str() {
            "WEP" => "wep",
            "SAE" | "WPA3" => "wpa3-personal",
            "NOPASS" | "" if network.password.is_empty() => "unsecured",
            _ => "wpa2-personal",
        }
        .into();
        Some(network)
    }

    pub fn to_qr(&self) -> String {
        let kind = match self.security.as_str() {
            "unsecured" => "nopass",
            "wep" => "WEP",
            "wpa3-personal" => "SAE",
            _ => "WPA",
        };
        let mut out = format!("WIFI:T:{kind};S:{};", escape(&self.ssid));
        if kind != "nopass" {
            out.push_str("P:");
            out.push_str(&escape(&self.password));
            out.push(';');
        }
        if self.hidden {
            out.push_str("H:true;");
        }
        out.push(';');
        out
    }

    // macOS 키체인과 CoreWLAN이 주는 보안 방식 이름을 CXF 값으로 바꾼다.
    pub fn security_from(name: &str) -> &'static str {
        let name = name.to_ascii_lowercase();
        if name.contains("wpa3") || name.contains("sae") {
            "wpa3-personal"
        } else if name.contains("wpa2") {
            "wpa2-personal"
        } else if name.contains("wpa") {
            "wpa-personal"
        } else if name.contains("wep") {
            "wep"
        } else if name.contains("none") || name.contains("open") || name.is_empty() {
            "unsecured"
        } else {
            "wpa2-personal"
        }
    }
}

fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        if matches!(c, '\\' | ';' | ',' | ':' | '"') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn fields(body: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            ';' => {
                if let Some((key, value)) = current.split_once(':') {
                    out.push((key.to_ascii_uppercase(), value.to_owned()));
                }
                current.clear();
            }
            _ => current.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::WifiNetwork;

    #[test]
    fn qr_round_trips_with_escapes() {
        let network = WifiNetwork {
            ssid: "Cafe; 2F".into(),
            password: "pa:ss,\\word".into(),
            security: "wpa2-personal".into(),
            hidden: true,
        };
        let qr = network.to_qr();
        assert_eq!(qr, r"WIFI:T:WPA;S:Cafe\; 2F;P:pa\:ss\,\\word;H:true;;");
        assert_eq!(WifiNetwork::parse_qr(&qr), Some(network));
    }

    #[test]
    fn reads_open_and_wpa3_networks() {
        let open = WifiNetwork::parse_qr("WIFI:S:Guest;T:nopass;P:;;");
        assert_eq!(open.map(|n| n.security), Some("unsecured".into()));
        let sae = WifiNetwork::parse_qr("WIFI:T:SAE;S:Home;P:secret;;");
        assert_eq!(sae.map(|n| n.security), Some("wpa3-personal".into()));
        assert_eq!(WifiNetwork::parse_qr("WIFI:T:WPA;;"), None);
        assert_eq!(WifiNetwork::security_from("WPA2/WPA3 Personal"), "wpa3-personal");
    }
}
