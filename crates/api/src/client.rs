use std::sync::Arc;

use parking_lot::RwLock;
use serde_json::Value;

use crate::cache::{Freshness, TtlCache};
use crate::codec;
use crate::error::{Code, Error, Result};
use crate::single_flight::SingleFlight;
use crate::spec::{RequestSpec, Session, now_millis};
use crate::transport::Transport;

#[derive(Clone)]
pub struct Api {
    transport: Arc<dyn Transport>,
    session: Arc<RwLock<Session>>,
    cache: TtlCache,
    flight: Arc<SingleFlight<Arc<Value>>>,
}

impl std::fmt::Debug for Api {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Api")
            .field("logged_in", &self.is_logged_in())
            .finish_non_exhaustive()
    }
}

impl Api {
    #[must_use]
    pub fn new(transport: Arc<dyn Transport>, session: Session, cache_capacity: u64) -> Self {
        Self {
            transport,
            session: Arc::new(RwLock::new(session)),
            cache: TtlCache::new(cache_capacity),
            flight: Arc::new(SingleFlight::new()),
        }
    }

    #[must_use]
    pub fn session(&self) -> Session {
        self.session.read().clone()
    }

    #[must_use]
    pub fn is_logged_in(&self) -> bool {
        self.session.read().is_logged_in()
    }

    pub fn set_account(&self, account: Option<crate::spec::Account>) {
        self.session.write().set_account(account);
    }

    pub fn update_device(&self, f: impl FnOnce(&mut Session)) {
        let mut guard = self.session.write();
        let account = guard.account.clone();
        f(&mut guard);
        guard.account = account;
    }

    #[must_use]
    pub fn transport(&self) -> &Arc<dyn Transport> {
        &self.transport
    }

    #[must_use]
    pub fn cache(&self) -> &TtlCache {
        &self.cache
    }

    #[must_use]
    pub fn coalesced(&self) -> u64 {
        self.flight.coalesced()
    }

    pub async fn call(&self, spec: RequestSpec, freshness: Freshness) -> Result<Value> {
        self.call_shared(spec, freshness).await.map(Arc::unwrap_or_clone)
    }

    pub async fn call_shared(&self, spec: RequestSpec, freshness: Freshness) -> Result<Arc<Value>> {
        if spec.requires_login() && !self.is_logged_in() {
            return Err(Error::NotLoggedIn);
        }

        let spec = if matches!(freshness, Freshness::SideEffect) {
            spec.extra_query("_lyra_t", now_millis().to_string())
        } else {
            spec
        };

        match self.dispatch(&spec, freshness).await {
            Err(error) if needs_verify(&error) => {
                let (edt, sid) = self.fingerprint()?;
                let retry = spec
                    .clone()
                    .param("edt", edt)
                    .param("sid", sid)
                    .timeout(std::time::Duration::from_secs(20));
                self.dispatch(&retry, Freshness::NoStore).await
            }
            other => other,
        }
    }

    pub async fn call_auth(&self, spec: RequestSpec) -> Result<Value> {
        self.call_auth_shared(spec).await.map(Arc::unwrap_or_clone)
    }

    pub async fn call_auth_shared(&self, spec: RequestSpec) -> Result<Arc<Value>> {
        self.call_shared(spec, Freshness::NoStore).await
    }

    pub fn fingerprint(&self) -> Result<(String, String)> {
        let session = self.session.read();
        let sim = lyra_proto::simulate_now(&lyra_proto::SimInputs {
            mid: &session.device.mid,
            userid: &session.userid().to_string(),
            dfid: session.dfid(),
            webgl: &session.device.webgl,
            ts_millis: now_millis(),
        })?;
        Ok((sim.edt, sim.sid))
    }

    async fn dispatch(&self, spec: &RequestSpec, freshness: Freshness) -> Result<Arc<Value>> {
        let request = {
            let session = self.session.read();
            spec.build(&session)
        };
        let cache_key = format!("{}::{}", spec.path, request.cache_key());
        let ttl = freshness.ttl();

        if let Some(body) = ttl.and_then(|_| self.cache.get(&cache_key)) {
            return codec::check_response(200, &body).map(Arc::new);
        }

        let transport = self.transport.clone();
        let key = cache_key.clone();
        let cache = self.cache.clone();
        self.flight
            .run(cache_key, || async move {
                let response = transport.execute(request).await?;
                let ssa = response.ssa_code().map(str::to_owned);
                let body = Arc::new(response.body);
                match codec::check_response(response.status, &body) {
                    Ok(value) => {
                        if let Some(ttl) = ttl {
                            cache.insert(key, body, ttl);
                        }
                        Ok(Arc::new(value))
                    }
                    Err(error) => Err(attach_ssa(error, ssa)),
                }
            })
            .await
    }
}

fn attach_ssa(error: Error, ssa: Option<String>) -> Error {
    let Some(ssa) = ssa else {
        return error;
    };
    let code = match &error {
        Error::Upstream { code, .. } => Some(*code),
        _ => None,
    };
    Error::NeedsVerify {
        ssa,
        code,
        source: Box::new(error),
    }
}

#[must_use]
pub fn needs_verify(error: &Error) -> bool {
    matches!(error, Error::NeedsVerify { .. }) || error.code() == Some(Code::NeedVerify)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::sync::Arc;

    use super::*;
    use crate::cache::Freshness;
    use crate::transport::MockTransport;

    fn session() -> Session {
        Session::new(lyra_proto::Device {
            guid: "e8456cee7fd2348cfa239342b10a23bd".to_owned(),
            mid: "12345678901234567890".to_owned(),
            mac: "02:00:00:00:00:00".to_owned(),
            dev: "ABCDEFGHIJ".to_owned(),
            webgl: "1".to_owned(),
            dfid: "DfidValue".to_owned(),
        })
    }

    #[tokio::test]
    async fn cached_response_does_not_hit_the_transport_twice() {
        let mock = Arc::new(MockTransport::new());
        mock.on_json("/v1/x", &serde_json::json!({"status": 1, "data": {"n": 1}}));
        let api = Api::new(mock.clone(), session(), 64);

        for _ in 0..3 {
            let value = api.call(RequestSpec::get("/v1/x"), Freshness::PLAYLIST).await.unwrap();
            assert_eq!(value["data"]["n"], 1);
        }
        assert_eq!(mock.count(), 1, "第二次起应命中 L1 缓存");
    }

    #[tokio::test]
    async fn side_effect_endpoints_bypass_cache_and_get_a_perturbation() {
        let mock = Arc::new(MockTransport::new());
        mock.on_json("/v1/add", &serde_json::json!({"status": 1}));
        let api = Api::new(mock.clone(), session(), 64);

        api.call(RequestSpec::post("/v1/add"), Freshness::SideEffect)
            .await
            .unwrap();
        api.call(RequestSpec::post("/v1/add"), Freshness::SideEffect)
            .await
            .unwrap();
        assert_eq!(mock.count(), 2, "有副作用的端点不能被缓存");
        for request in mock.requests() {
            assert!(
                request.query.iter().any(|(k, _)| k == "_lyra_t"),
                "必须追加毫秒扰动参数"
            );
        }
    }

    #[tokio::test]
    async fn business_error_is_surfaced() {
        let mock = Arc::new(MockTransport::new());
        mock.on_json("/v1/x", &serde_json::json!({"status": 0, "msg": "boom"}));
        let api = Api::new(mock.clone(), session(), 64);
        let error = api
            .call(RequestSpec::get("/v1/x"), Freshness::NoStore)
            .await
            .unwrap_err();
        assert!(matches!(error, Error::Upstream { .. }));
    }

    #[tokio::test]
    async fn ssa_code_triggers_exactly_one_fingerprint_retry() {
        let mock = Arc::new(MockTransport::new());
        mock.on_ssa(
            "/v1/verify",
            "SSA123",
            &serde_json::json!({"status": 0, "error_code": 20028, "error": "验证"}),
        );
        let api = Api::new(mock.clone(), session(), 64);
        let error = api
            .call(RequestSpec::get("/v1/verify"), Freshness::NoStore)
            .await
            .unwrap_err();
        assert_eq!(mock.count(), 2, "应当只重试一次");
        assert!(needs_verify(&error), "{error:?}");
        let retry = mock.last_request().unwrap();
        let names: Vec<&str> = retry.query.iter().map(|(k, _)| k.as_str()).collect();
        assert!(names.contains(&"sid"), "{names:?}");
        assert!(names.contains(&"edt"), "{names:?}");
    }

    #[tokio::test]
    async fn ssa_error_keeps_the_upstream_business_code() {
        let mock = Arc::new(MockTransport::new());
        mock.on_ssa(
            "/v1/verify",
            "SSA123",
            &serde_json::json!({"status": 0, "error_code": 20028, "error": "验证"}),
        );
        let api = Api::new(mock.clone(), session(), 64);
        let error = api
            .call(RequestSpec::get("/v1/verify"), Freshness::NoStore)
            .await
            .unwrap_err();
        assert_eq!(error.code(), Some(Code::NeedVerify), "{error:?}");
        assert!(needs_verify(&error));
        assert!(std::error::Error::source(&error).is_some(), "原始错误必须留在原因链中");
    }

    #[tokio::test]
    async fn ssa_header_alone_triggers_the_retry() {
        let mock = Arc::new(MockTransport::new());
        mock.on_ssa(
            "/tracker/v5/url",
            "gz_tx_event_deadbeef",
            &serde_json::json!({"errcode": 20028, "status": 0, "error": "本次请求需要验证"}),
        );
        let api = Api::new(mock.clone(), session(), 64);
        let error = api
            .call(RequestSpec::get("/tracker/v5/url"), Freshness::NoStore)
            .await
            .unwrap_err();
        assert_eq!(mock.count(), 2, "带 ssa-code 的失败应答必须重试一次");
        assert!(needs_verify(&error), "{error:?}");
        let retry = mock.last_request().unwrap();
        let names: Vec<&str> = retry.query.iter().map(|(k, _)| k.as_str()).collect();
        assert!(names.contains(&"sid"), "{names:?}");
        assert!(names.contains(&"edt"), "{names:?}");
    }

    #[tokio::test]
    async fn ssa_retry_succeeds_when_the_second_attempt_passes() {
        let mock = Arc::new(MockTransport::new());
        mock.on_ssa(
            "/v1/maybe",
            "SSA123",
            &serde_json::json!({"status": 0, "error_code": 20028}),
        );
        let mut ok = crate::transport::Response::json_body(&serde_json::json!({"status": 1, "data": {"ok": true}}));
        ok.headers.push(("ssa-code".to_owned(), "SSA123".to_owned()));
        mock.on("/v1/maybe", ok);
        let api = Api::new(mock.clone(), session(), 64);
        let value = api
            .call(RequestSpec::get("/v1/maybe"), Freshness::NoStore)
            .await
            .unwrap();
        assert_eq!(value["data"]["ok"], true);
    }

    #[tokio::test]
    async fn login_required_endpoint_rejects_anonymous_session() {
        let mock = Arc::new(MockTransport::new());
        let api = Api::new(mock.clone(), session(), 64);
        let error = api
            .call(RequestSpec::post("/v1/x").param("token", "T"), Freshness::NoStore)
            .await
            .unwrap_err();
        assert!(matches!(error, Error::NotLoggedIn));
        assert_eq!(mock.count(), 0, "未登录不应发出请求");
    }

    struct SlowTransport {
        inner: Arc<MockTransport>,
        delay: std::time::Duration,
    }

    #[async_trait::async_trait]
    impl crate::transport::Transport for SlowTransport {
        async fn execute(&self, request: crate::transport::Request) -> Result<crate::transport::Response> {
            tokio::time::sleep(self.delay).await;
            self.inner.execute(request).await
        }
    }

    #[tokio::test]
    async fn concurrent_posts_with_different_bodies_are_not_coalesced() {
        let mock = Arc::new(MockTransport::new());
        mock.on_json("/v4/delete_songs", &serde_json::json!({"status": 1}));
        let slow = Arc::new(SlowTransport {
            inner: mock.clone(),
            delay: std::time::Duration::from_millis(20),
        });
        let api = Api::new(slow, session(), 64);
        let spec = |fileid: i64| {
            RequestSpec::post("/v4/delete_songs").body(serde_json::json!({"listid": "2", "data": [{"fileid": fileid}]}))
        };
        let (first, second) = futures::join!(
            api.call(spec(11), Freshness::NoStore),
            api.call(spec(22), Freshness::NoStore)
        );
        first.unwrap();
        second.unwrap();
        assert_eq!(mock.count(), 2, "删不同的歌必须是两次请求");
        assert_eq!(api.coalesced(), 0, "不同请求体不能被合并");
    }

    #[tokio::test]
    async fn concurrent_identical_calls_are_coalesced() {
        let mock = Arc::new(MockTransport::new());
        mock.on_json("/v1/slow", &serde_json::json!({"status": 1}));
        let slow = Arc::new(SlowTransport {
            inner: mock.clone(),
            delay: std::time::Duration::from_millis(20),
        });
        let api = Api::new(slow, session(), 64);
        let futures = (0..6).map(|_| api.call(RequestSpec::get("/v1/slow"), Freshness::NoStore));
        let results = futures::future::join_all(futures).await;
        assert!(results.iter().all(std::result::Result::is_ok));
        assert_eq!(mock.count(), 1, "同 key 并发应被合并成一次");
        assert_eq!(api.coalesced(), 5);
    }

    #[test]
    fn fingerprint_is_generated_for_the_device() {
        let mock = Arc::new(MockTransport::new());
        let api = Api::new(mock, session(), 8);
        let (edt, sid) = api.fingerprint().unwrap();
        assert!(!edt.is_empty());
        assert!(!sid.is_empty());
        assert!(lyra_proto::base64_decode(&edt).is_ok());
    }
}
