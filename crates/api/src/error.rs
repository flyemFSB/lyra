use std::sync::Arc;

use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    BadUserid,
    MissingParam,
    NeedVerify,
    ListenReportFailed,
    DailyClaimFailed,
    AlreadyClaimed,
    Other(i64),
}

impl Code {
    #[must_use]
    pub const fn from_i64(code: i64) -> Self {
        match code {
            20002 => Self::BadUserid,
            20010 => Self::MissingParam,
            20028 => Self::NeedVerify,
            130_012 => Self::ListenReportFailed,
            131_001 => Self::DailyClaimFailed,
            297_002 => Self::AlreadyClaimed,
            other => Self::Other(other),
        }
    }
}

#[derive(Debug, Clone, Error)]
#[non_exhaustive]
pub enum Error {
    #[error("transport failed: {0}")]
    Transport(String),
    #[error("http {status}: {body}")]
    Http { status: u16, body: String },
    #[error("upstream error_code={code} msg={message}")]
    Upstream { code: i64, message: String },
    #[error("upstream still requires verification after retry (ssa-code={ssa})")]
    NeedsVerify {
        ssa: String,
        code: Option<i64>,
        #[source]
        source: Box<Error>,
    },
    #[error("empty data: {0}")]
    EmptyData(String),
    #[error("no copyright: {0}")]
    NoCopyright(String),
    #[error("entitlement required: {0}")]
    NotEntitled(String),
    #[error("login required")]
    NotLoggedIn,
    #[error("decode failed: {0}")]
    Decode(String),
    #[error("protocol: {0}")]
    Protocol(#[source] Arc<lyra_proto::Error>),
    #[error("invalid cache key: {0}")]
    InvalidCacheKey(String),
    #[error("io: {0}")]
    Io(#[source] Arc<std::io::Error>),
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(Arc::new(error))
    }
}

impl From<lyra_proto::Error> for Error {
    fn from(error: lyra_proto::Error) -> Self {
        Self::Protocol(Arc::new(error))
    }
}

impl Error {
    #[must_use]
    pub fn code(&self) -> Option<Code> {
        match self {
            Self::Upstream { code, .. } => Some(Code::from_i64(*code)),
            Self::NeedsVerify { code, .. } => Some(code.map_or(Code::NeedVerify, Code::from_i64)),
            _ => None,
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn io_errors_keep_their_source_chain() {
        let error = Error::from(std::io::Error::new(std::io::ErrorKind::NotFound, "缺少文件"));
        assert!(std::error::Error::source(&error).is_some(), "必须保留原始来源");
        assert!(error.to_string().contains("缺少文件"), "{error}");
    }

    #[test]
    fn protocol_errors_keep_their_source_chain() {
        let error = Error::from(lyra_proto::base64_decode("!!!").unwrap_err());
        assert!(std::error::Error::source(&error).is_some(), "必须保留原始来源");
        assert!(!error.to_string().is_empty(), "{error}");
    }

    #[test]
    fn needs_verify_keeps_the_upstream_business_code() {
        let error = Error::NeedsVerify {
            ssa: "SSA123".to_owned(),
            code: Some(20028),
            source: Box::new(Error::Upstream {
                code: 20028,
                message: "验证".to_owned(),
            }),
        };
        assert_eq!(error.code(), Some(Code::NeedVerify));
        assert!(std::error::Error::source(&error).is_some());
    }
}
