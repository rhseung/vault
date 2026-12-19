use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vault_macros::action;

use super::{layout, structured};
use crate::model::{Effect, Item, ItemId, Secret, State, WifiNetwork};
use crate::registry::{self, Change, Env, OpError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Input {
    /// Networks read from the Mac's keychain.
    #[serde(default)]
    pub networks: Vec<Network>,
    /// `WIFI:` texts from scanned QR codes.
    #[serde(default)]
    pub qr: Vec<Secret>,
    pub place: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Network {
    pub ssid: String,
    pub password: Secret,
    /// Any name macOS uses ("WPA2 Personal", "WPA3"); stored as a CXF security type.
    #[serde(default)]
    pub security: String,
    #[serde(default)]
    pub hidden: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Output {
    pub created: Vec<ItemId>,
    pub updated: Vec<ItemId>,
    pub unchanged: usize,
    pub unreadable: usize,
}

// 같은 SSID의 Wi-Fi 항목이 있으면 그 항목을 고친다. 장소와 메모는 사람이 적은 것이라 건드리지 않는다.
#[action(
    id = "item.wifi-import",
    summary = "Save Wi-Fi networks from the Mac's keychain or scanned QR codes",
    access = "write"
)]
pub fn run(state: &State, input: Input, env: &Env) -> Result<Change<Output>, OpError> {
    let spec = registry::item_type("wifi").ok_or_else(|| OpError::UnknownItemType("wifi".into()))?;
    let mut networks: Vec<WifiNetwork> = input
        .networks
        .into_iter()
        .map(|n| WifiNetwork {
            ssid: n.ssid,
            password: n.password.expose().to_owned(),
            security: WifiNetwork::security_from(&n.security).into(),
            hidden: n.hidden,
        })
        .collect();
    let mut unreadable = 0;
    for payload in &input.qr {
        match WifiNetwork::parse_qr(payload.expose()) {
            Some(network) => networks.push(network),
            None => unreadable += 1,
        }
    }
    let mut out = Output {
        created: Vec::new(),
        updated: Vec::new(),
        unchanged: 0,
        unreadable,
    };
    let mut effects = Vec::new();
    let mut touched: Vec<Item> = Vec::new();
    for (n, network) in networks.into_iter().enumerate() {
        if network.ssid.trim().is_empty() {
            out.unreadable += 1;
            continue;
        }
        let existing = touched
            .iter()
            .position(|i| structured::text(i, "ssid") == network.ssid)
            .map(|at| touched.remove(at))
            .or_else(|| {
                state
                    .items()
                    .find(|i| {
                        i.item_type == "wifi"
                            && i.trashed_ms.is_none()
                            && structured::text(i, "ssid") == network.ssid
                    })
                    .cloned()
            });
        let created = existing.is_none();
        let mut item = existing.unwrap_or_else(|| {
            let mut item = Item::new(
                ItemId(env.derived_id(n as u64)),
                spec.id,
                network.ssid.clone(),
                env.now_ms,
            );
            layout::materialize(&mut item, spec);
            item
        });
        let mut changed = structured::set(&mut item, "ssid", Secret::new(network.ssid.clone()));
        changed |= structured::set(&mut item, "password", Secret::new(network.password.clone()));
        changed |= structured::set(&mut item, "security", Secret::new(network.security.clone()));
        if network.hidden {
            changed |= structured::set(&mut item, "hidden", Secret::new("true"));
        }
        if created && let Some(place) = input.place.as_ref().filter(|p| !p.trim().is_empty()) {
            structured::set(&mut item, "place", Secret::new(place.clone()));
        }
        if created {
            out.created.push(item.id.clone());
        } else if changed {
            out.updated.push(item.id.clone());
        } else {
            out.unchanged += 1;
        }
        if created || changed {
            item.updated_ms = env.now_ms;
        }
        touched.push(item);
    }
    for item in touched {
        if out.created.contains(&item.id) || out.updated.contains(&item.id) {
            effects.push(Effect::PutItem(Box::new(item)));
        }
    }
    Ok(Change { effects, output: out })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::items::test_support::apply;
    use crate::model::State;
    use crate::registry::{Caller, Env};

    #[test]
    fn imports_by_ssid_and_makes_a_qr() {
        let mut state = State::default();
        let first = apply(
            &mut state,
            &super::SPEC,
            json!({
                "networks": [{ "ssid": "Home", "password": "secret", "security": "WPA2 Personal" }],
                "qr": ["WIFI:T:WPA;S:Cafe;P:latte;;", "not a qr"],
                "place": "Seoul"
            }),
        );
        let created = first.clone().map(|o| o["created"].as_array().map_or(0, Vec::len));
        assert_eq!(created, Some(2));
        assert_eq!(first.map(|o| o["unreadable"].clone()), Some(json!(1)));

        let again = apply(
            &mut state,
            &super::SPEC,
            json!({ "networks": [
                { "ssid": "Home", "password": "changed", "security": "WPA2 Personal" },
                { "ssid": "Cafe", "password": "latte", "security": "WPA2" }
            ] }),
        );
        assert_eq!(
            again.clone().map(|o| o["updated"].as_array().map_or(0, Vec::len)),
            Some(1)
        );
        assert_eq!(again.map(|o| o["unchanged"].clone()), Some(json!(1)));
        assert_eq!(state.items().count(), 2);

        let home = state.items().find(|i| i.title == "Home").map(|i| i.id.clone());
        let qr = crate::items::wifi_qr::SPEC
            .run(&state, json!({ "id": home }), &Env::fixed(Caller::Human))
            .map_or_default(|o| o.output);
        assert_eq!(qr["payload"], json!("WIFI:T:WPA;S:Home;P:changed;;"));
    }
}
