#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("无可用音频输出设备")]
    NoOutputDevice,

    #[error("获取输出设备配置失败: {0}")]
    OutputConfig(String),

    #[error("不支持的输出采样格式: {0}")]
    UnsupportedSampleFormat(String),

    #[error("创建音频输出流失败: {0}")]
    BuildStream(String),

    #[error("启动音频输出流失败: {0}")]
    PlayStream(String),

    #[error("启动解码线程失败: {0}")]
    SpawnThread(String),

    #[error("解码失败: {0}")]
    Decode(String),

    #[error("重采样失败: {0}")]
    Resample(String),
}
