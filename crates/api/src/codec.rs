use std::borrow::Cow;
use std::collections::VecDeque;

use serde_json::Value;

use crate::error::{Error, Result};

const MAX_DEPTH: u8 = 4;

#[must_use]
pub fn as_i64(value: &Value) -> i64 {
    match value {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)).unwrap_or(0),
        Value::String(s) => s
            .trim()
            .parse::<i64>()
            .or_else(|_| s.trim().parse::<f64>().map(|f| f as i64))
            .unwrap_or(0),
        Value::Bool(b) => i64::from(*b),
        _ => 0,
    }
}

#[must_use]
pub fn as_u64(value: &Value) -> u64 {
    u64::try_from(as_i64(value)).unwrap_or(0)
}

#[must_use]
pub fn as_str(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

#[must_use]
pub fn as_str_cow(value: &Value) -> Cow<'_, str> {
    match value {
        Value::String(s) => Cow::Borrowed(s.as_str()),
        Value::Number(n) => Cow::Owned(n.to_string()),
        Value::Bool(b) => Cow::Owned(b.to_string()),
        Value::Null => Cow::Borrowed(""),
        other => Cow::Owned(other.to_string()),
    }
}

#[must_use]
pub fn pick<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    let map = value.as_object()?;
    for key in keys {
        if let Some(found) = map.get(*key) {
            return Some(found);
        }
    }
    for (k, v) in map {
        if keys.iter().any(|want| k.eq_ignore_ascii_case(want)) {
            return Some(v);
        }
    }
    None
}

#[must_use]
pub fn pick_str(value: &Value, keys: &[&str]) -> String {
    pick(value, keys).map(as_str).unwrap_or_default()
}

#[must_use]
pub fn pick_str_cow<'a>(value: &'a Value, keys: &[&str]) -> Cow<'a, str> {
    pick(value, keys).map_or(Cow::Borrowed(""), as_str_cow)
}

#[must_use]
pub fn pick_i64(value: &Value, keys: &[&str]) -> i64 {
    pick(value, keys).map(as_i64).unwrap_or_default()
}

#[must_use]
pub fn pick_u64(value: &Value, keys: &[&str]) -> u64 {
    pick(value, keys).map(as_u64).unwrap_or_default()
}

#[must_use]
pub fn pick_path<'a>(value: &'a Value, path: &[&str]) -> Option<&'a Value> {
    let mut node = value;
    for segment in path {
        node = pick(node, &[*segment])?;
    }
    Some(node)
}

#[must_use]
pub fn pick_str_paths(value: &Value, paths: &[&[&str]]) -> String {
    paths
        .iter()
        .find_map(|path| pick_path(value, path))
        .map(as_str)
        .unwrap_or_default()
}

#[must_use]
pub fn pick_str_paths_cow<'a>(value: &'a Value, paths: &[&[&str]]) -> Cow<'a, str> {
    paths
        .iter()
        .find_map(|path| pick_path(value, path))
        .map_or(Cow::Borrowed(""), as_str_cow)
}

#[must_use]
pub fn pick_i64_paths(value: &Value, paths: &[&[&str]]) -> i64 {
    paths
        .iter()
        .find_map(|path| pick_path(value, path))
        .map(as_i64)
        .unwrap_or_default()
}

#[must_use]
pub fn pick_u64_paths(value: &Value, paths: &[&[&str]]) -> u64 {
    paths
        .iter()
        .find_map(|path| pick_path(value, path))
        .map(as_u64)
        .unwrap_or_default()
}

fn walk<'a>(root: &'a Value, mut visit: impl FnMut(&'a str, &'a Value, u8) -> bool) {
    let mut queue = VecDeque::from([(root, 0_u8)]);
    while let Some((node, depth)) = queue.pop_front() {
        if depth > MAX_DEPTH {
            continue;
        }
        match node {
            Value::Object(map) => {
                for (key, child) in map {
                    if visit(key.as_str(), child, depth) {
                        return;
                    }
                    queue.push_back((child, depth + 1));
                }
            }
            Value::Array(items) => {
                for child in items {
                    queue.push_back((child, depth + 1));
                }
            }
            _ => {}
        }
    }
}

fn matches(key: &str, keys: &[&str]) -> bool {
    keys.iter().any(|want| key.eq_ignore_ascii_case(want))
}

#[must_use]
pub fn find<'a>(root: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    let mut found = None;
    walk(root, |key, value, _| {
        if !matches(key, keys) {
            return false;
        }
        found = Some(value);
        true
    });
    found
}

#[must_use]
pub fn find_str(root: &Value, keys: &[&str]) -> String {
    find(root, keys).map(as_str).unwrap_or_default()
}

#[must_use]
pub fn find_i64(root: &Value, keys: &[&str]) -> i64 {
    find(root, keys).map(as_i64).unwrap_or_default()
}

#[must_use]
pub fn find_u64(root: &Value, keys: &[&str]) -> u64 {
    find(root, keys).map(as_u64).unwrap_or_default()
}

#[must_use]
pub fn find_array<'a>(root: &'a Value, keys: &[&str]) -> Option<&'a Vec<Value>> {
    let mut found = None;
    walk(root, |key, value, _| match value {
        Value::Array(items) if matches(key, keys) => {
            found = Some(items);
            true
        }
        _ => false,
    });
    found
}

#[must_use]
pub fn error_message(value: &Value) -> String {
    let message = pick_str(
        value,
        &["msg", "error", "errmsg", "message", "error_msg", "errorMessage"],
    );
    if message.is_empty() {
        truncate(&value.to_string(), 200)
    } else {
        message
    }
}

#[must_use]
pub fn decode_session_body(cipher: &[u8], secret: &str) -> String {
    lyra_proto::secret_decrypt_bytes(cipher, secret)
        .ok()
        .filter(|bytes| !bytes.is_empty())
        .map_or_else(
            || String::from_utf8_lossy(cipher).into_owned(),
            |bytes| String::from_utf8_lossy(&bytes).into_owned(),
        )
}

pub fn check_business(value: &Value) -> Result<()> {
    let status_failed = pick(value, &["status"]).is_some_and(|status| as_i64(status) == 0);
    let code_failed = pick(value, &["error_code"]).is_some_and(|code| as_i64(code) != 0);
    if !status_failed && !code_failed {
        return Ok(());
    }
    Err(Error::Upstream {
        code: pick_i64(value, &["error_code"]),
        message: error_message(value),
    })
}

pub fn check_response(status: u16, body: &[u8]) -> Result<Value> {
    if !(200..300).contains(&status) {
        return Err(Error::Http {
            status,
            body: truncate(&String::from_utf8_lossy(body), 512),
        });
    }
    let value: Value = serde_json::from_slice(body).map_err(|e| {
        Error::Decode(format!(
            "invalid json body: {e}; head={}",
            truncate(&String::from_utf8_lossy(body), 200)
        ))
    })?;
    check_business(&value)?;
    Ok(value)
}

pub(crate) fn truncate(text: &str, max: usize) -> String {
    if let Some((index, _)) = text.char_indices().nth(max) {
        let mut out = String::with_capacity(index + '…'.len_utf8());
        out.push_str(&text[..index]);
        out.push('…');
        out
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::float_cmp)]

    use super::*;
    use serde_json::json;

    #[test]
    fn session_body_falls_back_to_plaintext() {
        let secret = "abc123";
        let encrypted = lyra_proto::secret_encrypt_with(r#"{"status":1,"data":{"dfid":"X"}}"#, secret).unwrap();
        let cipher = lyra_proto::base64_decode(&encrypted.base64).unwrap();
        assert!(decode_session_body(&cipher, secret).contains("dfid"));
        let plain = br#"{"data":null,"status":0,"error_code":20006}"#;
        assert_eq!(decode_session_body(plain, secret), String::from_utf8_lossy(plain));
    }

    #[test]
    fn coerces_numbers_and_strings() {
        assert_eq!(as_i64(&json!(12)), 12);
        assert_eq!(as_i64(&json!("12")), 12);
        assert_eq!(as_i64(&json!(12.9)), 12);
        assert_eq!(as_u64(&json!("7")), 7);
        assert_eq!(as_str(&json!(9)), "9");
    }

    #[test]
    fn picks_by_candidate_keys_case_insensitively() {
        let v = json!({"SongName": "x", "timelen": "3000"});
        assert_eq!(pick_str(&v, &["songname"]), "x");
        assert_eq!(pick_i64(&v, &["duration", "timelen"]), 3000);
    }

    #[test]
    fn picks_by_path() {
        let v = json!({"trans_param": {"union_cover": "http://c/1.jpg"}});
        assert_eq!(pick_str_paths(&v, &[&["trans_param", "union_cover"]]), "http://c/1.jpg");
        assert_eq!(
            pick_str_paths(&v, &[&["img"], &["trans_param", "union_cover"]]),
            "http://c/1.jpg"
        );
    }

    #[test]
    fn finds_arrays_at_any_depth_by_candidate_key() {
        let v = json!({"data": {"song_list": [1, 2, 3]}});
        assert_eq!(find_array(&v, &["song_list", "songs"]).unwrap().len(), 3);
        let nested = json!({"data": {"info": {"songs": [{"hash": "a"}]}}});
        assert_eq!(find_array(&nested, &["songs"]).unwrap().len(), 1);
        assert!(find_array(&json!({"data": {}}), &["songs"]).is_none());
    }

    #[test]
    fn honours_depth_limit() {
        let deep = json!({"a": {"b": {"c": {"d": {"e": {"songs": [1]}}}}}});
        assert!(find_array(&deep, &["songs"]).is_none());
    }

    #[test]
    fn business_failure_on_zero_status() {
        let err = check_business(&json!({"status": 0, "msg": "boom"})).unwrap_err();
        assert!(matches!(err, Error::Upstream { code: 0, .. }));
        assert!(check_business(&json!({"status": "0"})).is_err());
    }

    #[test]
    fn missing_status_is_not_a_failure() {
        assert!(check_business(&json!({"candidates": [{"id": 1, "accesskey": "k"}]})).is_ok());
        assert!(check_business(&json!({"error_code": 0, "content": "x"})).is_ok());
        assert!(check_business(&json!({"content": "x", "contenttype": 0})).is_ok());
        assert!(check_business(&json!({})).is_ok());
        assert!(check_business(&json!({"candidates": [], "status": 0})).is_err());
    }

    #[test]
    fn business_failure_on_non_zero_error_code() {
        let err = check_business(&json!({"status": 1, "error_code": 20028, "error": "验证"})).unwrap_err();
        assert_eq!(err.code(), Some(crate::error::Code::NeedVerify));
        assert!(check_business(&json!({"status": 1, "error_code": 0})).is_ok());
        assert!(check_business(&json!({"status": 1})).is_ok());
    }

    #[test]
    fn http_status_is_rejected() {
        let err = check_response(502, b"nope").unwrap_err();
        assert!(matches!(err, Error::Http { status: 502, .. }));
    }
}
