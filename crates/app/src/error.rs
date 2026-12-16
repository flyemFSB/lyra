use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("api: {0}")]
    Api(#[source] lyra_api::Error),
    #[error("store: {0}")]
    Store(#[from] lyra_store::Error),
    #[error("audio: {0}")]
    Audio(String),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("需要先登录")]
    NotLoggedIn,
    #[error("没有可播放的音质（请求 {requested}；可用 {available:?}）")]
    NoPlayableQuality { requested: String, available: Vec<String> },
    #[error("需要行为验证（ssa-code={0}）")]
    NeedsVerify(String),
    #[error("这首歌暂无版权（已下架）")]
    NoCopyright,
    #[error("完整版需要会员或购买，且没有试听片段")]
    NotEntitled,
    #[error("参数错误: {0}")]
    Invalid(String),
}

impl From<lyra_api::Error> for Error {
    fn from(error: lyra_api::Error) -> Self {
        match error {
            lyra_api::Error::NotLoggedIn => Self::NotLoggedIn,
            lyra_api::Error::NeedsVerify { ssa, .. } => Self::NeedsVerify(ssa),
            lyra_api::Error::NoCopyright(_) => Self::NoCopyright,
            lyra_api::Error::NotEntitled(_) => Self::NotEntitled,
            other => Self::Api(other),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn api_errors_keep_their_source_chain() {
        let error = Error::from(lyra_api::Error::Upstream {
            code: 20028,
            message: "需要验证".to_owned(),
        });
        let source = std::error::Error::source(&error).expect("必须保留上游错误链");
        assert!(matches!(
            source.downcast_ref::<lyra_api::Error>(),
            Some(lyra_api::Error::Upstream { code: 20028, .. })
        ));
    }

    #[test]
    fn upstream_no_copyright_is_still_flattened_to_the_friendly_variant() {
        let error = Error::from(lyra_api::Error::NoCopyright("已下架".to_owned()));
        assert!(matches!(error, Error::NoCopyright));
        assert_eq!(format!("{error}"), "这首歌暂无版权（已下架）");
    }
}
