use std::borrow::Cow;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use lyra_proto::consts::{APPID, CLIENTVER, KG_RC, KG_REC, KG_RF, KG_THASH, UA_DEFAULT};
use lyra_proto::{Params, Val, sign_key, signature_android};

use crate::error::{Error, Result};
use crate::transport::{Method, Request};

pub const GATEWAY: &str = "https://gateway.kugou.com";
pub const LOGIN_GATEWAY: &str = "https://loginserviceretry.kugou.com";
pub const CAPTCHA_BASE: &str = "http://login.user.kugou.com";
pub const USER_SERVICE: &str = "https://userservice.kugou.com";
pub const LYRICS_BASE: &str = "https://lyrics.kugou.com";
pub const VIP_BASE: &str = "https://kugouvip.kugou.com";
pub const CLOUD_ROUTER: &str = "cloudlist.service.kugou.com";

#[must_use]
pub fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

#[must_use]
pub fn now_secs() -> i64 {
    now_millis() / 1000
}

#[derive(Debug, Clone)]
pub struct Session {
    pub device: lyra_proto::Device,
    pub account: Option<Account>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub userid: i64,
    pub token: String,
    pub vip_type: i64,
    pub vip_token: String,
}

impl Session {
    #[must_use]
    pub fn new(device: lyra_proto::Device) -> Self {
        Self { device, account: None }
    }

    #[must_use]
    pub fn with_account(mut self, account: Account) -> Self {
        self.account = Some(account);
        self
    }

    pub fn set_account(&mut self, account: Option<Account>) {
        self.account = account;
    }

    #[must_use]
    pub fn userid(&self) -> i64 {
        self.account.as_ref().map_or(0, |a| a.userid)
    }

    #[must_use]
    pub fn token(&self) -> &str {
        self.account.as_ref().map_or("", |a| a.token.as_str())
    }

    #[must_use]
    pub fn vip_type(&self) -> i64 {
        self.account.as_ref().map_or(0, |a| a.vip_type)
    }

    #[must_use]
    pub fn is_logged_in(&self) -> bool {
        self.account
            .as_ref()
            .is_some_and(|a| a.userid != 0 && !a.token.is_empty())
    }

    #[must_use]
    pub fn dfid(&self) -> &str {
        self.device.dfid_or_dash()
    }
}

#[derive(Debug, Clone)]
pub struct RequestSpec {
    pub method: Method,
    pub base_url: String,
    pub path: String,
    pub params: Params,
    pub body: Option<serde_json::Value>,
    pub raw_body: Option<Vec<u8>>,
    pub headers: Vec<(String, String)>,
    pub clear_default_params: bool,
    pub encrypt_key: bool,
    pub dfid_override: Option<String>,
    pub extra_query: Vec<(String, String)>,
    pub timeout: Option<Duration>,
}

impl RequestSpec {
    #[must_use]
    pub fn get(path: impl Into<String>) -> Self {
        Self::new(Method::Get, path)
    }

    #[must_use]
    pub fn post(path: impl Into<String>) -> Self {
        Self::new(Method::Post, path)
    }

    fn new(method: Method, path: impl Into<String>) -> Self {
        Self {
            method,
            base_url: GATEWAY.to_owned(),
            path: path.into(),
            params: Params::new(),
            body: None,
            raw_body: None,
            headers: Vec::new(),
            clear_default_params: false,
            encrypt_key: false,
            dfid_override: None,
            extra_query: Vec::new(),
            timeout: Some(Duration::from_secs(15)),
        }
    }

    #[must_use]
    pub fn base(mut self, base: impl Into<String>) -> Self {
        self.base_url = base.into();
        self
    }

    #[must_use]
    pub fn param(mut self, key: impl Into<String>, value: impl Into<Val>) -> Self {
        self.params.set(key, value);
        self
    }

    #[must_use]
    pub fn body(mut self, body: serde_json::Value) -> Self {
        self.raw_body = None;
        self.body = Some(body);
        self
    }

    #[must_use]
    pub fn raw_body(mut self, body: impl Into<Vec<u8>>) -> Self {
        self.body = None;
        self.raw_body = Some(body.into());
        self
    }

    #[must_use]
    pub fn header(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((key.into(), value.into()));
        self
    }

    #[must_use]
    pub fn clear_default_params(mut self) -> Self {
        self.clear_default_params = true;
        self
    }

    #[must_use]
    pub fn encrypt_key(mut self) -> Self {
        self.encrypt_key = true;
        self
    }

    #[must_use]
    pub fn dfid(mut self, dfid: impl Into<String>) -> Self {
        self.dfid_override = Some(dfid.into());
        self
    }

    #[must_use]
    pub fn extra_query(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.extra_query.push((key.into(), value.into()));
        self
    }
    #[must_use]
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    #[must_use]
    pub fn requires_login(&self) -> bool {
        self.params.contains("token") || self.body.as_ref().is_some_and(|body| body.get("token").is_some())
    }

    #[must_use]
    pub fn build(&self, session: &Session) -> Request {
        debug_assert!(
            !(self.body.is_some() && self.raw_body.is_some()),
            "body 与 raw_body 互斥：设置其一必须清除另一个"
        );
        let mut params = Params::new();
        let dfid = self.dfid_override.as_deref().unwrap_or_else(|| session.dfid());

        if !self.clear_default_params {
            params
                .set("dfid", dfid)
                .set("mid", session.device.mid.clone())
                .set("uuid", "-")
                .set("appid", APPID)
                .set("clientver", CLIENTVER)
                .set("clienttime", now_secs());
            let token = session.token();
            if !token.is_empty() {
                params.set("token", token);
            }
            let userid = session.userid();
            if userid != 0 {
                params.set("userid", userid);
            }
        }

        for (key, value) in self.params.iter() {
            params.set(key, value.clone());
        }

        if self.encrypt_key {
            let key = sign_key(
                params.get_str("hash").unwrap_or_default(),
                params.get_str("mid").unwrap_or_default(),
                param_i64(&params, "userid", 0),
                u32::try_from(param_i64(&params, "appid", i64::from(APPID))).unwrap_or(APPID),
            );
            params.set("key", key);
        }

        let body_bytes: Option<Vec<u8>> = match (&self.body, &self.raw_body) {
            (Some(value), _) => Some(value.to_string().into_bytes()),
            (None, Some(raw)) => Some(raw.clone()),
            (None, None) => None,
        };
        let body_string = body_bytes.as_deref().map_or(Cow::Borrowed(""), String::from_utf8_lossy);

        if !params.contains("signature") {
            params.set("signature", signature_android(&params, &body_string));
        }

        let mut layers: Vec<(String, String)> = Vec::with_capacity(self.headers.len() + 9);
        layers.push(("User-Agent".to_owned(), UA_DEFAULT.to_owned()));
        if self.body.is_some() {
            layers.push(("Content-Type".to_owned(), "application/json".to_owned()));
        }
        layers.extend(self.headers.iter().cloned());
        layers.push(("dfid".to_owned(), dfid.to_owned()));
        layers.push(("mid".to_owned(), session.device.mid.clone()));
        layers.push(("kg-rc".to_owned(), KG_RC.to_owned()));
        layers.push(("kg-thash".to_owned(), KG_THASH.to_owned()));
        layers.push(("kg-rec".to_owned(), KG_REC.to_owned()));
        layers.push(("kg-rf".to_owned(), KG_RF.to_owned()));
        if let Some(clienttime) = params.get("clienttime").map(Val::render) {
            layers.push(("clienttime".to_owned(), clienttime));
        }

        let mut query = params.to_pairs();
        query.extend(self.extra_query.iter().cloned());

        let mut request = Request::new(self.method, combine_urls(&self.base_url, &self.path));
        request.query = query;
        request.headers = merge_headers(layers);
        request.body = body_bytes;
        request.timeout = self.timeout;
        request
    }
}

fn param_i64(params: &Params, key: &str, fallback: i64) -> i64 {
    params.get(key).map_or(fallback, |value| match value {
        Val::Raw(text) => text.trim().parse::<i64>().unwrap_or(fallback),
        Val::Json(json) => crate::codec::as_i64(json),
    })
}

fn combine_urls(base: &str, path: &str) -> String {
    let base = base.trim_end_matches('/');
    let path = path.trim_start_matches('/');
    if path.is_empty() {
        base.to_owned()
    } else {
        format!("{base}/{path}")
    }
}

fn merge_headers(layers: Vec<(String, String)>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::with_capacity(layers.len());
    for (key, value) in layers {
        match out.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(&key)) {
            Some(slot) => slot.1 = value,
            None => out.push((key, value)),
        }
    }
    out
}

pub fn ensure_logged_in(session: &Session) -> Result<()> {
    if session.is_logged_in() {
        Ok(())
    } else {
        Err(Error::NotLoggedIn)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    fn session() -> Session {
        Session::new(lyra_proto::Device {
            guid: "e8456cee7fd2348cfa239342b10a23bd".to_owned(),
            mid: "12345678901234567890".to_owned(),
            mac: "02:00:00:00:00:00".to_owned(),
            dev: "ABCDEFGHIJ".to_owned(),
            webgl: "1".to_owned(),
            dfid: "DfidValue".to_owned(),
        })
        .with_account(Account {
            userid: 2_043_841_403,
            token: "TOKEN123".to_owned(),
            vip_type: 0,
            vip_token: String::new(),
        })
    }

    #[test]
    fn combine_urls_matches_axios() {
        assert_eq!(combine_urls("https://a.com/", "/v1/x"), "https://a.com/v1/x");
        assert_eq!(combine_urls("https://a.com", "v1/x"), "https://a.com/v1/x");
        assert_eq!(
            combine_urls("https://a.com", "youth/v1/song/single_card_recommend"),
            "https://a.com/youth/v1/song/single_card_recommend"
        );
    }

    #[test]
    fn default_params_and_headers_are_injected() {
        let request = RequestSpec::get("/v1/x").build(&session());
        let names: Vec<&str> = request.query.iter().map(|(k, _)| k.as_str()).collect();
        for expected in [
            "dfid",
            "mid",
            "uuid",
            "appid",
            "clientver",
            "clienttime",
            "token",
            "userid",
            "signature",
        ] {
            assert!(names.contains(&expected), "缺少 {expected}: {names:?}");
        }
        assert_eq!(request.get_header("kg-rf"), Some("B9EDA08A64250DEFFBCADDEE00F8F25F"));
        assert_eq!(request.get_header("User-Agent"), Some(lyra_proto::consts::UA_DEFAULT));
        assert_eq!(request.get_header("dfid"), Some("DfidValue"));
    }

    #[test]
    fn raw_body_enters_the_signature_and_the_request() {
        let raw = "QUJD";
        let request = RequestSpec::post("/risk/v2/r_register_dev")
            .param("part", 1)
            .raw_body(raw.as_bytes().to_vec())
            .build(&session());
        assert_eq!(request.body.as_deref(), Some(raw.as_bytes()));
        let signature = request
            .query
            .iter()
            .find(|(key, _)| key == "signature")
            .map(|(_, value)| value.clone())
            .unwrap();
        let params = |body: &str| {
            let mut params = lyra_proto::Params::new();
            for (key, value) in &request.query {
                if key != "signature" {
                    params.set(key.clone(), value.clone());
                }
            }
            lyra_proto::signature_android(&params, body)
        };
        assert_eq!(signature, params(raw), "签名必须包含原始请求体");
        assert_ne!(signature, params(""), "不含 body 的签名必须不同（否则本测试无效）");
    }

    #[test]
    fn anonymous_session_omits_token_and_userid() {
        let anonymous = Session::new(lyra_proto::Device {
            guid: "g".to_owned(),
            mid: "1".to_owned(),
            mac: String::new(),
            dev: String::new(),
            webgl: String::new(),
            dfid: "-".to_owned(),
        });
        let request = RequestSpec::get("/v1/x").build(&anonymous);
        assert!(!request.query.iter().any(|(k, _)| k == "token"));
        assert!(!request.query.iter().any(|(k, _)| k == "userid"));
    }

    #[test]
    fn clear_default_params_keeps_only_module_params() {
        let request = RequestSpec::get("/v1/search")
            .clear_default_params()
            .param("hash", "abc")
            .build(&session());
        let names: Vec<&str> = request.query.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(names, vec!["hash", "signature"]);
        assert_eq!(request.get_header("clienttime"), None);
        assert_eq!(request.get_header("dfid"), Some("DfidValue"));
    }

    #[test]
    fn explicit_ua_overrides_default_but_kg_headers_win() {
        let request = RequestSpec::get("/v1/x")
            .header("User-Agent", "custom")
            .header("mid", "OVERRIDDEN")
            .build(&session());
        assert_eq!(request.get_header("User-Agent"), Some("custom"));
        assert_eq!(request.get_header("mid"), Some("12345678901234567890"));
    }

    #[test]
    fn encrypt_key_injects_sign_key_into_the_signature() {
        let without = RequestSpec::get("/tracker/v5/url")
            .param("hash", "ABC")
            .build(&session());
        let with = RequestSpec::get("/tracker/v5/url")
            .param("hash", "ABC")
            .encrypt_key()
            .build(&session());
        let key_of = |r: &Request| r.query.iter().find(|(k, _)| k == "key").map(|(_, v)| v.clone());
        assert!(key_of(&without).is_none());
        assert_eq!(
            key_of(&with).unwrap(),
            lyra_proto::sign_key("ABC", "12345678901234567890", 2_043_841_403, APPID)
        );
        let sig_of = |r: &Request| {
            r.query
                .iter()
                .find(|(k, _)| k == "signature")
                .map(|(_, v)| v.clone())
                .unwrap()
        };
        assert_ne!(sig_of(&without), sig_of(&with), "key 必须进入签名串");
    }

    #[test]
    fn extra_query_is_not_signed() {
        let plain = RequestSpec::get("/v1/x").build(&session());
        let perturbed = RequestSpec::get("/v1/x").extra_query("_t", "12345").build(&session());
        let sig = |r: &Request| {
            r.query
                .iter()
                .find(|(k, _)| k == "signature")
                .map(|(_, v)| v.clone())
                .unwrap()
        };
        assert_eq!(sig(&plain), sig(&perturbed));
    }

    #[test]
    fn body_is_signed_exactly_as_it_is_sent() {
        let body = serde_json::json!({"listid": 2, "userid": 2043841403});
        let request = RequestSpec::post("/v1/x").body(body.clone()).build(&session());
        assert_eq!(request.body.as_deref().unwrap(), body.to_string().as_bytes());
    }

    #[test]
    fn body_and_raw_body_are_mutually_exclusive() {
        let raw_first = RequestSpec::post("/v1/x")
            .raw_body(b"raw".to_vec())
            .body(serde_json::json!({"a": 1}));
        assert!(raw_first.body.is_some());
        assert!(raw_first.raw_body.is_none());
        let json_first = RequestSpec::post("/v1/x")
            .body(serde_json::json!({"a": 1}))
            .raw_body(b"raw".to_vec());
        assert!(json_first.raw_body.is_some());
        assert!(json_first.body.is_none());
    }

    #[test]
    fn login_style_headers_are_the_ones_the_reference_sends() {
        let request = RequestSpec::get("/v1/x").build(&session());
        assert_eq!(request.get_header("kg-rc"), Some("1"));
        assert_eq!(request.get_header("kg-thash"), Some("5d816a0"));
        assert_eq!(request.get_header("kg-rec"), Some("1"));
    }
}
