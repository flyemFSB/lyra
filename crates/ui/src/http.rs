use futures::future::BoxFuture;
use gpui_kit::http_client::http::HeaderValue;
use gpui_kit::http_client::{AsyncBody, HttpClient, Request, Response, Url};

pub(crate) struct LyraHttpClient {
    client: reqwest::Client,
    runtime: tokio::runtime::Handle,
}

impl LyraHttpClient {
    pub(crate) fn new(runtime: tokio::runtime::Handle) -> Self {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .pool_max_idle_per_host(10)
            .build()
            .unwrap_or_default();
        Self { client, runtime }
    }
}

impl HttpClient for LyraHttpClient {
    fn user_agent(&self) -> Option<&HeaderValue> {
        None
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }

    fn send(&self, req: Request<AsyncBody>) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        let client = self.client.clone();
        let runtime = self.runtime.clone();

        Box::pin(async move {
            let (parts, _body) = req.into_parts();
            let uri = parts.uri.to_string();
            let method = parts.method;

            let response_task = runtime.spawn(async move {
                let reqwest_method = reqwest::Method::from_bytes(method.as_str().as_bytes())
                    .map_err(|e| anyhow::anyhow!("无效 HTTP 方法: {e}"))?;

                let mut req_builder = client.request(reqwest_method, &uri);
                for (name, value) in &parts.headers {
                    if let (Ok(h_name), Ok(h_val)) = (
                        reqwest::header::HeaderName::from_bytes(name.as_ref()),
                        reqwest::header::HeaderValue::from_bytes(value.as_ref()),
                    ) {
                        req_builder = req_builder.header(h_name, h_val);
                    }
                }

                let resp = req_builder
                    .send()
                    .await
                    .map_err(|e| anyhow::anyhow!("网络请求失败 ({uri}): {e}"))?;

                let status_u16 = resp.status().as_u16();
                let status = gpui_kit::http_client::StatusCode::from_u16(status_u16)
                    .map_err(|e| anyhow::anyhow!("无效状态码: {e}"))?;

                let mut response_builder = gpui_kit::http_client::Response::builder().status(status);
                for (name, value) in resp.headers() {
                    if let (Ok(h_name), Ok(h_val)) = (
                        gpui_kit::http_client::http::HeaderName::from_bytes(name.as_ref()),
                        gpui_kit::http_client::http::HeaderValue::from_bytes(value.as_ref()),
                    ) {
                        response_builder = response_builder.header(h_name, h_val);
                    }
                }

                let bytes = resp
                    .bytes()
                    .await
                    .map_err(|e| anyhow::anyhow!("读取图片流失败 ({uri}): {e}"))?;
                let body = AsyncBody::from_bytes(bytes);
                let response = response_builder
                    .body(body)
                    .map_err(|e| anyhow::anyhow!("构造响应失败: {e}"))?;
                Ok::<_, anyhow::Error>(response)
            });

            match response_task.await {
                Ok(result) => result,
                Err(join_err) => Err(anyhow::anyhow!("Tokio 任务调度异常: {join_err}")),
            }
        })
    }
}
