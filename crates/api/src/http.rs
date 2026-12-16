use async_trait::async_trait;

use crate::error::{Error, Result};
use crate::transport::{ChunkSink, Method, Request, Response, Transport};

const READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

#[derive(Debug, Clone)]
pub struct ReqwestTransport {
    client: reqwest::Client,
}

impl Default for ReqwestTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl ReqwestTransport {
    #[must_use]
    pub fn new() -> Self {
        Self::try_new().unwrap_or_else(|_| Self {
            client: reqwest::Client::new(),
        })
    }

    pub fn try_new() -> Result<Self> {
        let client = reqwest::Client::builder()
            .http2_adaptive_window(true)
            .read_timeout(READ_TIMEOUT)
            .build()
            .map_err(|error| Error::Transport(format!("构建 HTTP 客户端失败: {error}")))?;
        Ok(Self { client })
    }

    fn transport_error(error: reqwest::Error) -> Error {
        Error::Transport(error.without_url().to_string())
    }

    fn request(&self, request: Request) -> reqwest::RequestBuilder {
        let Request {
            method,
            url,
            query,
            headers,
            body,
            timeout,
        } = request;
        let method = match method {
            Method::Get => reqwest::Method::GET,
            Method::Post => reqwest::Method::POST,
        };
        let mut builder = self.client.request(method, &url);
        if !query.is_empty() {
            builder = builder.query(&query);
        }
        for (key, value) in &headers {
            builder = builder.header(key, value);
        }
        if let Some(body) = body {
            builder = builder.body(body);
        }
        if let Some(timeout) = timeout {
            builder = builder.timeout(timeout);
        }
        builder
    }
}

#[async_trait]
impl Transport for ReqwestTransport {
    async fn execute(&self, request: Request) -> Result<Response> {
        let response = self
            .request(request)
            .send()
            .await
            .map_err(ReqwestTransport::transport_error)?;
        let status = response.status().as_u16();
        let headers = response
            .headers()
            .iter()
            .map(|(key, value)| (key.as_str().to_owned(), value.to_str().unwrap_or_default().to_owned()))
            .collect();
        let body = response
            .bytes()
            .await
            .map_err(ReqwestTransport::transport_error)?
            .to_vec();
        Ok(Response { status, headers, body })
    }

    async fn execute_streaming(&self, request: Request, sink: &mut (dyn ChunkSink + Send)) -> Result<()> {
        let mut response = self
            .request(request)
            .send()
            .await
            .map_err(ReqwestTransport::transport_error)?;
        if !response.status().is_success() {
            return Err(Error::Http {
                status: response.status().as_u16(),
                body: crate::codec::truncate(&response.text().await.unwrap_or_default(), 512),
            });
        }
        sink.expected_len(response.content_length());
        while let Some(chunk) = response.chunk().await.map_err(ReqwestTransport::transport_error)? {
            sink.chunk(&chunk);
        }
        Ok(())
    }
}
