use std::fmt::Write as _;

use rsa::BigUint;
use serde::{Deserialize, Serialize};

use crate::cipher::{md5_hex, random_string_with};
use crate::rng::{JsRng, OsRng};

#[must_use]
pub fn mid_from_guid(guid: &str) -> String {
    let digest = md5_hex(guid.as_bytes());
    let parsed = BigUint::parse_bytes(digest.as_bytes(), 16);
    debug_assert!(parsed.is_some(), "md5 十六进制串必须可解析为大整数");
    parsed.map_or_else(|| "0".to_owned(), |v| v.to_str_radix(10))
}

fn push_guid_segment(out: &mut String, rng: &mut impl JsRng) {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let v = (65536.0 * (1.0 + rng.next_f64())) as i64;
    let start = out.len();
    let _ = write!(out, "{v:x}");
    out.remove(start);
}

#[must_use]
pub fn random_uuid(rng: &mut impl JsRng) -> String {
    let mut out = String::with_capacity(36);
    for i in 0..8 {
        if matches!(i, 2..=5) {
            out.push('-');
        }
        push_guid_segment(&mut out, rng);
    }
    out
}

#[must_use]
pub fn random_webgl(rng: &mut impl JsRng) -> String {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let hi = (rng.next_f64() * 4_294_967_295.0).floor() as u64;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let lo = (rng.next_f64() * 4_294_967_295.0).floor() as u64;
    ((hi << 32) | lo).to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    #[serde(default)]
    pub guid: String,
    #[serde(default)]
    pub mid: String,
    #[serde(default)]
    pub mac: String,
    #[serde(default)]
    pub dev: String,
    #[serde(default)]
    pub webgl: String,
    #[serde(default)]
    pub dfid: String,
}

impl Device {
    #[must_use]
    pub fn generate() -> Self {
        let mut rng = OsRng;
        Self::generate_with(&mut rng)
    }

    #[must_use]
    pub fn generate_with(rng: &mut impl JsRng) -> Self {
        let guid = md5_hex(random_uuid(rng).as_bytes());
        let mid = mid_from_guid(&guid);
        Self {
            guid,
            mid,
            mac: "02:00:00:00:00:00".to_owned(),
            dev: random_string_with(rng, 10),
            webgl: random_webgl(rng),
            dfid: "-".to_owned(),
        }
    }

    #[must_use]
    pub fn dfid_or_dash(&self) -> &str {
        if self.dfid.is_empty() { "-" } else { &self.dfid }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::rng::Mulberry32;

    #[test]
    fn mid_matches_reference_vectors() {
        assert_eq!(
            mid_from_guid("e1f2a3b4c5d6e7f8091a2b3c4d5e6f70"),
            "93471393307406524540615984101025407175"
        );
        assert_eq!(
            mid_from_guid("e8456cee7fd2348cfa239342b10a23bd"),
            "150330140572226157714874292511398898608"
        );
    }

    #[test]
    fn guid_hash_is_32_hex_chars() {
        let guid = md5_hex(b"550e8400-e29b-41d4-a716-446655440000");
        assert_eq!(guid, "e8456cee7fd2348cfa239342b10a23bd");
        assert_eq!(guid.len(), 32);
    }

    #[test]
    fn generated_device_is_self_consistent() {
        let mut rng = Mulberry32::new(0x1234_5678);
        let d = Device::generate_with(&mut rng);
        assert_eq!(d.guid.len(), 32);
        assert!(d.guid.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(d.mid, mid_from_guid(&d.guid));
        assert_eq!(d.dev.len(), 10);
        assert_eq!(d.mac, "02:00:00:00:00:00");
        assert_eq!(d.dfid_or_dash(), "-");
    }

    #[test]
    fn generated_device_is_reproducible_from_the_seeded_rng() {
        let mut first = Mulberry32::new(42);
        let mut second = Mulberry32::new(42);
        let a = Device::generate_with(&mut first);
        let b = Device::generate_with(&mut second);
        assert_eq!(a.dev, b.dev, "dev 也必须来自注入的随机源");
        assert_eq!(a.guid, b.guid);
        assert_eq!(a.webgl, b.webgl);
    }

    #[test]
    fn random_uuid_has_uuid_shape() {
        let mut rng = Mulberry32::new(7);
        let u = random_uuid(&mut rng);
        let parts: Vec<usize> = u.split('-').map(str::len).collect();
        assert_eq!(parts, vec![8, 4, 4, 4, 12]);
    }

    #[test]
    fn legacy_device_without_new_fields_still_deserializes() {
        let legacy = br#"{"guid":"e8456cee7fd2348cfa239342b10a23bd","mid":"12345678901234567890","mac":"02:00:00:00:00:00","dev":"ABCDEFGHIJ"}"#;
        let device: Device = serde_json::from_slice(legacy).unwrap();
        assert_eq!(device.guid, "e8456cee7fd2348cfa239342b10a23bd");
        assert_eq!(device.mid, "12345678901234567890");
        assert_eq!(device.dev, "ABCDEFGHIJ");
        assert_eq!(device.webgl, "");
        assert_eq!(device.dfid, "");
    }

    #[test]
    fn random_webgl_is_decimal_u64() {
        let mut rng = Mulberry32::new(99);
        let v = random_webgl(&mut rng);
        assert!(v.parse::<u64>().is_ok(), "{v}");
    }
}
