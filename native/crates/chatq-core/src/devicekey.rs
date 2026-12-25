//! config.json's `device.answerKey`: the desk device's answer key, which the
//! ask hook and the permit bridge try beside the phone's
//! (docs/desk-device-spec.md, section 11 item 5). The device's link never
//! calls this. A secret, held in [Zeroizing] and never logged.

use crate::gates::unroll;
use crate::json;
use crate::secret;
use crate::wire;
use serde_json::Value;
use zeroize::Zeroizing;

pub type DeviceKey = Zeroizing<Vec<u8>>;

/// The key when `device.on` is true and `answerKey` opens to 32 bytes.
pub fn read(cfg: &Value) -> Option<DeviceKey> {
    let device = unroll(json::get(Some(cfg), "device"));
    if !json::get(device, "on").is_some_and(|v| json::eq_true(Some(v))) {
        return None;
    }
    let text = secret::unprotect(json::get(device, "answerKey"))?;
    let key = Zeroizing::new(wire::b64url_decode(&text)?);
    (key.len() == 32).then_some(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const KEY: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";

    fn cfg(on: Value, value: &str) -> Value {
        json!({"device": {"on": on, "answerKey": {"value": value, "protected": false}}})
    }

    #[test]
    fn a_key_is_read_only_while_the_device_is_on() {
        let key = read(&cfg(json!(true), KEY)).unwrap();
        assert_eq!(key.to_vec(), (0..32).collect::<Vec<u8>>());
        for off in [
            cfg(json!(false), KEY),
            cfg(Value::Null, KEY),
            cfg(json!(true), ""),
            cfg(json!(true), &KEY[..40]),
            json!({"device": {"on": true}}),
            json!({}),
        ] {
            assert!(read(&off).is_none(), "{off}");
        }
    }
}
