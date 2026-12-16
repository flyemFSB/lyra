pub mod mock;

pub use mock::MockTransport;

use std::time::Duration;

use async_trait::async_trait;

use crate::error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

impl Method {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub query: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    pub timeout: Option<Duration>,
}

impl Request {
    #[must_use]
    pub fn new(method: Method, url: impl Into<String>) -> Self {
        Self {
            method,
            url: url.into(),
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
            timeout: None,
        }
    }

    #[must_use]
    pub fn query(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.query.push((key.into(), value.into()));
        self
    }

    #[must_use]
    pub fn header(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((key.into(), value.into()));
        self
    }

    #[must_use]
    pub fn body(mut self, body: Vec<u8>) -> Self {
        self.body = Some(body);
        self
    }

    #[must_use]
    pub fn get_header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    #[must_use]
    pub fn full_url(&self) -> String {
        if self.query.is_empty() {
            return self.url.clone();
        }
        match url::Url::parse(&self.url) {
            Ok(mut parsed) => {
                parsed
                    .query_pairs_mut()
                    .extend_pairs(self.query.iter().map(|(k, v)| (k, v)));
                parsed.to_string()
            }
            Err(_) => self.url.clone(),
        }
    }

    const VOLATILE_QUERY: &'static [&'static str] = &[
        "clienttime",
        "clienttime_ms",
        "visit_time",
        "last_time",
        "key",
        "p",
        "signature",
        "_lyra_t",
    ];

    const VOLATILE_BODY: &'static [&'static str] = &[
        "clienttime",
        "clienttime_ms",
        "visit_time",
        "last_time",
        "key",
        "p",
        "_lyra_t",
    ];

    const KEY_SEP: char = '\u{1f}';

    #[must_use]
    pub fn cache_key(&self) -> String {
        let (host_path, query) = match url::Url::parse(&self.url) {
            Ok(parsed) => {
                let mut host_path = String::from(parsed.host_str().unwrap_or_default());
                host_path.push_str(parsed.path());
                (host_path, Self::encoded_query(&self.query))
            }
            Err(_) => (self.url.clone(), Self::encoded_query(&self.query)),
        };
        let digest = self.body.as_deref().map_or_else(String::new, Self::body_digest);
        let method = self.method.as_str();
        let mut key = String::with_capacity(method.len() + host_path.len() + query.len() + digest.len() + 3);
        key.push_str(method);
        key.push(Self::KEY_SEP);
        key.push_str(&host_path);
        key.push(Self::KEY_SEP);
        key.push_str(&query);
        key.push(Self::KEY_SEP);
        key.push_str(&digest);
        key
    }

    fn encoded_query(query: &[(String, String)]) -> String {
        let mut pairs: Vec<(&str, &str)> = query
            .iter()
            .filter(|(k, _)| !Self::VOLATILE_QUERY.contains(&k.as_str()))
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        pairs.sort_unstable();
        let mut serializer = url::form_urlencoded::Serializer::new(String::new());
        for (key, value) in pairs {
            serializer.append_pair(key, value);
        }
        serializer.finish()
    }

    fn body_digest(body: &[u8]) -> String {
        match serde_json::from_slice::<serde_json::Value>(body) {
            Ok(serde_json::Value::Object(mut map)) => {
                map.retain(|key, _| !Self::VOLATILE_BODY.contains(&key.as_str()));
                lyra_proto::sha256_hex(serde_json::Value::Object(map).to_string().as_bytes())
            }
            _ => lyra_proto::sha256_hex(body),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    #[must_use]
    pub fn new(status: u16, body: Vec<u8>) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body,
        }
    }

    #[must_use]
    pub fn json_body(value: &serde_json::Value) -> Self {
        Self {
            status: 200,
            headers: vec![("content-type".to_owned(), "application/json".to_owned())],
            body: value.to_string().into_bytes(),
        }
    }

    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    #[must_use]
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    #[must_use]
    pub fn ssa_code(&self) -> Option<&str> {
        self.header("ssa-code").filter(|s| !s.is_empty())
    }
}

pub trait ChunkSink: Send {
    fn expected_len(&mut self, _len: Option<u64>) {}

    fn chunk(&mut self, bytes: &[u8]);
}

#[async_trait]
pub trait Transport: Send + Sync + 'static {
    async fn execute(&self, request: Request) -> Result<Response>;

    async fn execute_streaming(&self, request: Request, sink: &mut (dyn ChunkSink + Send)) -> Result<()> {
        let response = self.execute(request).await?;
        if !(200..300).contains(&response.status) {
            return Err(Error::Http {
                status: response.status,
                body: crate::codec::truncate(&String::from_utf8_lossy(&response.body), 512),
            });
        }
        sink.expected_len(Some(response.body.len() as u64));
        sink.chunk(&response.body);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn cache_key_ignores_volatile_query_params() {
        let a = Request::new(Method::Get, "https://gateway.kugou.com/v7/get_all_list")
            .query("userid", "1")
            .query("clienttime", "1750000000")
            .query("signature", "aaa");
        let b = Request::new(Method::Get, "https://gateway.kugou.com/v7/get_all_list")
            .query("userid", "1")
            .query("clienttime", "1750000999")
            .query("signature", "bbb");
        assert_eq!(a.cache_key(), b.cache_key(), "时间流逝后键必须稳定");
        let expected = ["GET", "gateway.kugou.com/v7/get_all_list", "userid=1", ""].join("\u{1f}");
        assert_eq!(a.cache_key(), expected);
    }

    #[test]
    fn cache_key_distinguishes_ambiguous_query_parameters() {
        let a = Request::new(Method::Get, "https://g.kugou.com/v1/x")
            .query("a", "1")
            .query("b", "2");
        let b = Request::new(Method::Get, "https://g.kugou.com/v1/x").query("a", "1&b=2");
        assert_ne!(a.cache_key(), b.cache_key(), "参数值不得与参数分隔符混淆");
    }

    #[test]
    fn cache_key_includes_the_http_method() {
        let get = Request::new(Method::Get, "https://g.kugou.com/v1/x").query("userid", "1");
        let post = Request::new(Method::Post, "https://g.kugou.com/v1/x").query("userid", "1");
        assert_ne!(get.cache_key(), post.cache_key(), "方法必须参与缓存键");
    }

    #[test]
    fn cache_key_includes_the_request_body() {
        let a = Request::new(Method::Post, "https://g.kugou.com/v2/get_res_privilege/lite")
            .query("userid", "1")
            .body(
                serde_json::json!({"resource": [{"hash": "a"}]})
                    .to_string()
                    .into_bytes(),
            );
        let b = Request::new(Method::Post, "https://g.kugou.com/v2/get_res_privilege/lite")
            .query("userid", "1")
            .body(
                serde_json::json!({"resource": [{"hash": "b"}]})
                    .to_string()
                    .into_bytes(),
            );
        assert_ne!(a.cache_key(), b.cache_key(), "换歌曲不能共用缓存");
        assert_eq!(a.cache_key(), a.clone().cache_key(), "同请求必须稳定");
    }

    #[test]
    fn cache_key_ignores_volatile_body_fields() {
        let build = |clienttime: i64| {
            Request::new(Method::Post, "https://g.kugou.com/v2/personal_recommend").body(
                serde_json::json!({"clienttime": clienttime, "key": format!("k{clienttime}"), "mode": "normal"})
                    .to_string()
                    .into_bytes(),
            )
        };
        assert_eq!(build(1).cache_key(), build(2).cache_key());
    }

    #[test]
    fn cache_key_keeps_identity_params() {
        let a = Request::new(Method::Get, "https://g.kugou.com/v1/x").query("userid", "1");
        let b = Request::new(Method::Get, "https://g.kugou.com/v1/x").query("userid", "2");
        assert_ne!(a.cache_key(), b.cache_key(), "换账号不能共用缓存");
        let c = Request::new(Method::Post, "https://g.kugou.com/v4/delete_songs")
            .body(serde_json::json!({"data": [{"fileid": 1}]}).to_string().into_bytes());
        let d = Request::new(Method::Post, "https://g.kugou.com/v4/delete_songs")
            .body(serde_json::json!({"data": [{"fileid": 2}]}).to_string().into_bytes());
        assert_ne!(c.cache_key(), d.cache_key(), "删不同歌曲不能共用单飞键");
    }

    #[test]
    fn cache_key_is_order_insensitive() {
        let a = Request::new(Method::Get, "https://g.kugou.com/v1/x")
            .query("b", "2")
            .query("a", "1");
        let b = Request::new(Method::Get, "https://g.kugou.com/v1/x")
            .query("a", "1")
            .query("b", "2");
        assert_eq!(a.cache_key(), b.cache_key());
    }

    #[test]
    fn full_url_percent_encodes_the_query() {
        let request = Request::new(Method::Get, "https://g.kugou.com/v1/search")
            .query("keyword", "周杰伦 🎵")
            .query("page", "1");
        let url = request.full_url();
        assert!(url.starts_with("https://g.kugou.com/v1/search?"), "{url}");
        assert!(!url.contains(' '), "空格必须被编码: {url}");
        assert!(!url.contains("周"), "非 ASCII 必须被编码: {url}");
    }
}
