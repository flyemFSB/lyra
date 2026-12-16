#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("打开数据库失败: {0}")]
    Database(#[from] redb::DatabaseError),
    #[error("数据目录已被另一个 lyra 实例占用（GUI 正在运行？）：{0}")]
    Busy(String),
    #[error("事务失败: {0}")]
    Transaction(#[from] Box<redb::TransactionError>),
    #[error("表操作失败: {0}")]
    Table(#[from] redb::TableError),
    #[error("存储后端失败: {0}")]
    Storage(#[from] redb::StorageError),
    #[error("提交事务失败: {0}")]
    Commit(#[from] redb::CommitError),
    #[error("JSON 编解码失败: {0}")]
    Json(#[from] serde_json::Error),
    #[error("IO 失败: {0}")]
    Io(#[from] std::io::Error),
    #[error("凭据存储失败: {0}")]
    Secret(#[source] keyring::Error),
    #[error("凭据存储状态异常: {0}")]
    SecretState(String),
    #[error("数据库 schema 版本 {found} 高于当前程序支持的 {supported}")]
    SchemaVersion { found: u64, supported: u64 },
    #[error("参数非法: {0}")]
    Invalid(String),
}

pub type Result<T, E = Error> = core::result::Result<T, E>;
