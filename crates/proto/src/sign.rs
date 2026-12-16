use std::fmt::Write as _;

use crate::cipher::{md5_hex, md5_hex_parts};
use crate::consts::{SALT_MD5, SALT_REGISTER, SALT_SIGNKEY, SALT_WEB};
use crate::params::Params;

#[must_use]
pub fn signature_android(params: &Params, body: &str) -> String {
    md5_hex_parts(&[
        SALT_MD5.as_bytes(),
        params.sorted_kv_by_key().as_bytes(),
        body.as_bytes(),
        SALT_MD5.as_bytes(),
    ])
}

#[must_use]
pub fn signature_web(params: &Params, body: &str) -> String {
    md5_hex_parts(&[
        SALT_WEB.as_bytes(),
        params.sorted_kv().as_bytes(),
        body.as_bytes(),
        SALT_WEB.as_bytes(),
    ])
}

#[must_use]
pub fn signature_register(params: &Params) -> String {
    md5_hex_parts(&[
        SALT_REGISTER.as_bytes(),
        params.sorted_values().as_bytes(),
        SALT_REGISTER.as_bytes(),
    ])
}

#[must_use]
pub fn sign_key(hash: &str, mid: &str, userid: i64, appid: u32) -> String {
    let mut buf = String::with_capacity(hash.len() + SALT_SIGNKEY.len() + mid.len() + 32);
    let _ = write!(buf, "{hash}{SALT_SIGNKEY}{appid}{mid}{userid}");
    md5_hex(buf.as_bytes())
}

#[must_use]
pub fn sign_params_key(data: i64, appid: u32, clientver: u32) -> String {
    let mut buf = String::with_capacity(64);
    let _ = write!(buf, "{appid}{SALT_MD5}{clientver}{data}");
    md5_hex(buf.as_bytes())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::consts::{APPID, CLIENTVER};

    #[test]
    fn sign_key_and_params_key_are_stable() {
        assert_eq!(
            sign_key("HASHABCDEF0123456789", "12345678901234567890", 2043841403, APPID),
            "b17dc2425bb03196dbff0a4e502fc54c"
        );
        assert_eq!(
            sign_params_key(1_750_000_000_000, APPID, CLIENTVER),
            "c86cabec1fccc685f21b02d5e2400407"
        );
    }

    #[test]
    fn signature_register_sorts_values_only() {
        let mut p = Params::new();
        p.set("dfid", "ABC")
            .set("mid", "99")
            .set("uuid", "-")
            .set("platid", 1)
            .set("part", 1);
        assert_eq!(signature_register(&p), "230e3285ab006712c1e80921c6d92d4b");
    }
}
