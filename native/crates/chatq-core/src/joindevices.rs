//! Join's device list, for the phone setup window's `devices` op: the request
//! URL and the answer's body read, as [Get-ChatqJoinDevicesUrl](src/phone.ps1)
//! and [ConvertFrom-ChatqJoinDevices](src/phone.ps1) do. Nothing is sent here.

use serde_json::Value;

use crate::json::{get, to_ps_string, truthy};
use crate::phonesetup::GROUPS;
use crate::uripart::uri_part;

/// One row: a device on the account, or one of Join's own groups.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub model: String,
    /// Join's `deviceType` as text (`[string]$_.Type`); `group` for a group.
    pub kind: String,
}

/// Why there is no list: the op's `code` and `error`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub code: &'static str,
    pub error: String,
}

/// `listDevices` for `key`. The URL holds the key: it goes to the request and
/// nowhere else.
pub fn list_url(key: &str) -> String {
    format!(
        "https://joinjoaomgcd.appspot.com/_ah/api/registration/v1/listDevices?apikey={}",
        uri_part(key.trim())
    )
}

/// Join's fixed groups, which end every list.
pub fn groups() -> [Device; 3] {
    GROUPS.map(|(id, name)| Device {
        id: id.into(),
        name: name.into(),
        model: String::new(),
        kind: "group".into(),
    })
}

/// The answer's body as the account's devices, the groups after them. JSON is
/// read strictly: what only .NET would take is not JSON here.
pub fn parse(body: &str) -> Result<Vec<Device>, Refused> {
    let refused = |code, error: &str| Refused {
        code,
        error: error.to_string(),
    };
    let nothing = || refused("join-error", "Join sent back nothing");
    if body.trim().is_empty() {
        return Err(nothing());
    }
    let o: Value = serde_json::from_str(body)
        .map_err(|_| refused("join-error", "Join sent back something that is not JSON"))?;
    if !truthy(Some(&o)) {
        return Err(nothing());
    }
    let field = |name| get(Some(&o), name);
    if truthy(field("userAuthError")) {
        return Err(refused("join-refused", "Join refused the API key"));
    }
    if !truthy(field("success")) {
        let said = field("errorMessage").filter(|m| truthy(Some(m)));
        return Err(match said {
            Some(m) => refused("join-error", &to_ps_string(Some(m))),
            None => refused("join-error", "Join did not list the devices"),
        });
    }
    // `@($o.records)`: a lone value is a list of one
    let records = match field("records") {
        Some(Value::Array(a)) => a.as_slice(),
        Some(one) => std::slice::from_ref(one),
        None => &[],
    };
    let mut list: Vec<Device> = records
        .iter()
        .filter(|r| truthy(Some(r)) && truthy(get(Some(r), "deviceId")))
        .map(|r| {
            let text = |name| to_ps_string(get(Some(r), name));
            Device {
                id: text("deviceId"),
                name: text("deviceName"),
                model: text("model"),
                kind: text("deviceType"),
            }
        })
        .collect();
    list.extend(groups());
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_trimmed_and_escaped_into_the_url() {
        assert_eq!(
            list_url(" ab c&d=1 "),
            "https://joinjoaomgcd.appspot.com/_ah/api/registration/v1/listDevices?apikey=ab%20c%26d%3D1"
        );
    }
}
