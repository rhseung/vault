use serde::{Deserialize, Serialize};

use super::Script;

pub const KOREA: &str = "KR";

// 한국 주소는 도로명, 지번, 상세, 참고항목과 영문 도로명을 따로 갖는다. 그 밖의 나라는 두 줄 + 도시, 지역, 우편번호다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PostalAddress {
    pub country: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub postal_code: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub road: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub jibun: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub extra: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub latin: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub line1: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub line2: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub city: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub region: String,
}

impl Default for PostalAddress {
    fn default() -> Self {
        Self {
            country: KOREA.into(),
            postal_code: String::new(),
            road: String::new(),
            jibun: String::new(),
            detail: String::new(),
            extra: String::new(),
            latin: String::new(),
            line1: String::new(),
            line2: String::new(),
            city: String::new(),
            region: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parts<'a> {
    pub line1: &'a str,
    pub line2: &'a str,
    pub city: &'a str,
    pub region: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Labels {
    pub line1: &'static str,
    pub line2: &'static str,
    pub city: &'static str,
    pub region: &'static str,
    pub postal_code: &'static str,
}

impl PostalAddress {
    pub fn parse(value: &str) -> Option<Self> {
        serde_json::from_str(value).ok()
    }

    pub fn to_value(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn is_korean(&self) -> bool {
        self.country.eq_ignore_ascii_case(KOREA)
    }

    // 영문 도로명은 "45, Bongjeong-ro, Hwaseong-si, Gyeonggi-do"처럼 뒤에서부터 시·도, 시·군·구 순이다.
    pub fn parts(&self, script: Script) -> Parts<'_> {
        if !self.is_korean() {
            return Parts {
                line1: &self.line1,
                line2: &self.line2,
                city: &self.city,
                region: &self.region,
            };
        }
        match script {
            Script::Hangul => Parts {
                line1: &self.road,
                line2: &self.detail,
                city: "",
                region: "",
            },
            Script::Latin => {
                let mut pieces = self.latin.rsplitn(3, ',').map(str::trim);
                let region = pieces.next().unwrap_or_default();
                let city = pieces.next().unwrap_or_default();
                match pieces.next() {
                    Some(street) => Parts {
                        line1: street,
                        line2: &self.detail,
                        city,
                        region,
                    },
                    None => Parts {
                        line1: self.latin.trim(),
                        line2: &self.detail,
                        city: "",
                        region: "",
                    },
                }
            }
        }
    }

    pub fn street(&self, script: Script) -> String {
        let parts = self.parts(script);
        let mut line1 = parts.line1.to_owned();
        if self.is_korean() && script == Script::Hangul && !self.extra.is_empty() {
            line1 = format!("{line1} ({})", self.extra);
        }
        let separator = if self.is_korean() && script == Script::Hangul {
            " "
        } else {
            ", "
        };
        [line1.as_str(), parts.line2]
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(separator)
    }

    pub fn fill(&self, token: &str, script: Script) -> Option<String> {
        let parts = self.parts(script);
        let value = match token {
            "street-address" => self.street(script),
            "address-line1" => parts.line1.to_owned(),
            "address-line2" => parts.line2.to_owned(),
            "address-level2" => parts.city.to_owned(),
            "address-level1" => parts.region.to_owned(),
            "postal-code" => self.postal_code.clone(),
            "country" => self.country.clone(),
            _ => return None,
        };
        (!value.is_empty()).then_some(value)
    }

    pub fn lines(&self, script: Script) -> Vec<String> {
        let parts = self.parts(script);
        let postal = self.postal_code.as_str();
        let lines: Vec<String> = if self.is_korean() && script == Script::Hangul {
            vec![postal.to_owned(), self.street(script)]
        } else {
            let country = self.country.to_ascii_uppercase();
            let locality = match country.as_str() {
                "US" | "CA" | "AU" => format!("{}, {} {postal}", parts.city, parts.region),
                "GB" | "IE" => [parts.city, postal].join("\n"),
                "JP" => format!("〒{postal} {} {}", parts.region, parts.city),
                _ => format!("{postal} {}", parts.city),
            };
            let region = if matches!(country.as_str(), "US" | "CA" | "AU" | "JP" | "GB" | "IE") {
                ""
            } else {
                parts.region
            };
            [parts.line1, parts.line2, locality.as_str(), region]
                .into_iter()
                .flat_map(|l| l.split('\n'))
                .map(str::to_owned)
                .collect()
        };
        lines
            .into_iter()
            .map(|l| l.trim().trim_matches(',').trim().to_owned())
            .filter(|l| !l.is_empty())
            .collect()
    }

    pub fn labels(country: &str) -> Labels {
        match country.to_ascii_uppercase().as_str() {
            "US" => Labels {
                line1: "Street 1",
                line2: "Street 2",
                city: "City",
                region: "State",
                postal_code: "ZIP",
            },
            "GB" | "IE" => Labels {
                line1: "Address line 1",
                line2: "Address line 2",
                city: "Town",
                region: "County",
                postal_code: "Postcode",
            },
            "CA" => Labels {
                line1: "Street 1",
                line2: "Street 2",
                city: "City",
                region: "Province",
                postal_code: "Postal code",
            },
            "JP" => Labels {
                line1: "番地",
                line2: "建物名",
                city: "市区町村",
                region: "都道府県",
                postal_code: "郵便番号",
            },
            _ => Labels {
                line1: "Address line 1",
                line2: "Address line 2",
                city: "City",
                region: "Region",
                postal_code: "Postal code",
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PostalAddress, Script};

    fn home() -> PostalAddress {
        PostalAddress {
            postal_code: "18280".into(),
            road: "경기도 화성시 정남면 봉정로2번길 45".into(),
            jibun: "경기도 화성시 정남면 괘랑리 1".into(),
            detail: "101동 1203호".into(),
            extra: "괘랑리".into(),
            latin: "45, Bongjeong-ro 2beon-gil, Jeongnam-myeon, Hwaseong-si, Gyeonggi-do".into(),
            ..PostalAddress::default()
        }
    }

    #[test]
    fn fills_korean_forms_in_korean() {
        let a = home();
        assert_eq!(a.fill("postal-code", Script::Hangul).as_deref(), Some("18280"));
        assert_eq!(
            a.fill("street-address", Script::Hangul).as_deref(),
            Some("경기도 화성시 정남면 봉정로2번길 45 (괘랑리) 101동 1203호")
        );
        assert_eq!(
            a.fill("address-line2", Script::Hangul).as_deref(),
            Some("101동 1203호")
        );
    }

    #[test]
    fn splits_the_english_road_address_for_english_forms() {
        let a = home();
        assert_eq!(
            a.fill("address-level1", Script::Latin).as_deref(),
            Some("Gyeonggi-do")
        );
        assert_eq!(
            a.fill("address-level2", Script::Latin).as_deref(),
            Some("Hwaseong-si")
        );
        assert_eq!(
            a.fill("address-line1", Script::Latin).as_deref(),
            Some("45, Bongjeong-ro 2beon-gil, Jeongnam-myeon")
        );
    }

    #[test]
    fn formats_us_addresses() {
        let a = PostalAddress {
            country: "US".into(),
            line1: "1 Infinite Loop".into(),
            city: "Cupertino".into(),
            region: "CA".into(),
            postal_code: "95014".into(),
            ..PostalAddress::default()
        };
        assert_eq!(a.lines(Script::Latin), ["1 Infinite Loop", "Cupertino, CA 95014"]);
        assert_eq!(PostalAddress::labels("us").postal_code, "ZIP");
    }

    #[test]
    fn round_trips_through_its_value() {
        assert_eq!(PostalAddress::parse(&home().to_value()), Some(home()));
    }
}
