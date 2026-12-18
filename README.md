# Lyra（天琴）

<p align="center">
  <img src="assets/logo.svg" width="120" height="120" alt="Lyra Logo" />
</p>

<p align="center">
  <strong>基于 Rust 2024 与 GPUI 构建的 Windows 原生桌面音乐客户端</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-2024-orange.svg" alt="Rust 2024" />
  <img src="https://img.shields.io/badge/Minimum_Rust-1.99-blue.svg" alt="Rust 1.99+" />
  <img src="https://img.shields.io/badge/GUI-GPUI_0.7.3-6f42c1.svg" alt="GPUI" />
  <img src="https://img.shields.io/badge/Platform-Windows_x64-lightgrey.svg" alt="Windows x64" />
  <img src="https://img.shields.io/badge/unsafe-forbid-brightgreen.svg" alt="forbid unsafe" />
  <img src="https://img.shields.io/badge/Version-0.4.0-success.svg" alt="Version 0.4.0" />
  <img src="https://img.shields.io/badge/License-MIT-green.svg" alt="License MIT" />
</p>

## 项目简介

**Lyra（天琴）** 是一个使用纯 Rust 技术栈与 **GPUI** 渲染引擎实现的桌面音乐客户端。项目采用 8 个 crate 组成的工作区，将协议、网络接口、本地存储、音频管线、应用服务与界面呈现分层解耦；除 `lyra-ui` 与桌面入口 `lyra` 外，其余核心 crate 均不依赖 GPUI，可完全离线测试。

当前版本为 **v0.4.0**，仅面向 **Windows x64**，同时提供图形界面与命令行（CLI）两种使用方式。

> [!NOTE]
> 本项目仅用于软件工程、Rust 系统编程与桌面 GUI 设计的技术研究与交流，禁止用于任何商业用途。
>
> 客户端不内置任何账号，不提供、不上传、也不分发任何受版权保护的音频媒体文件；播放内容均来自第三方上游服务，版权归原权利人所有。

> [!IMPORTANT]
> 完整图形界面依赖 Windows 系统能力（WASAPI 音频输出、Windows 凭据管理器）与 Inno Setup 安装包格式；其他桌面平台目前未做适配。

## 功能特性

### 图形界面

| 模块 | 说明 |
| --- | --- |
| 发现 | 登录后展示每日推荐歌曲；支持个人电台（红心电台）播放与续取。 |
| 搜索 | 顶部全局搜索框，回车检索；结果分为「综合 / 单曲 / 歌单 / 歌手 / 专辑」五个标签页，支持分页续取与卡片预览。 |
| 我的歌单 | 侧边栏区分「创建的歌单」与「收藏的歌单」，支持折叠；「我喜欢」使用专属红心封面；歌单页提供「播放全部」「批量操作」（全选、添加到歌单、移除所选）。 |
| 曲目表格 | 桌面端多列表格（序号 / 标题 / 歌手 / 专辑 / 时长）；当前曲目显示跳动均衡器；行悬浮显示收藏红心与更多操作，支持「添加到歌单」与「从歌单移除」。 |
| 歌词页 | 封面取色驱动弥散背景光晕、黑胶唱台视觉、逐行景深衰减排版；点击任意歌词行跳转播放，播放时平滑跟随当前句。 |
| 播放条 | 播放 / 暂停、上一首 / 下一首、三种播放模式（列表循环 / 单曲循环 / 随机播放）、可拖动进度条、播放队列面板、收藏红心、音量滑块与静音恢复。 |
| 音质 | 支持「标准 128K / 高品 320K / 无损 / Hi-Res」偏好设置，列表与播放条展示实测音质徽标（标准 / HQ / SQ / Hi-Res）；切换音质会从当前位置重新起播，偏好自动持久化。 |
| 登录 | 手机号 + 短信验证码登录弹窗；登录态、昵称与头像同步展示；退出登录会清除本地凭据。 |
| 设置 | 畅听 VIP 状态与每日一键领取、显示主题（浅色 / 深色 / 跟随系统）、音质偏好、缓存目录与容量上限（512 MiB / 1 GiB / 2 GiB / 4 GiB）、清除网络缓存、退出登录（含二次确认）、版本信息。 |

### 键盘快捷键

| 快捷键 | 功能 |
| --- | --- |
| `Ctrl+K` | 聚焦顶部全局搜索框 |
| `Esc` | 关闭当前浮层 / 弹窗 |
| `Alt+←` | 返回上一页导航 |
| `Alt+→` | 前进到下一页导航 |

### 音频管线

- **流式播放**：播放地址解析后通过单飞（single-flight）下载并写入磁盘缓存，`GrowingFile` 支持边下边播与随机定位；超过 30 秒无新数据会判定停滞并报错。
- **解码**：基于 `symphonia`，启用 FLAC、MP3、Vorbis、Ogg、WAV、AAC、ISO MP4 与 PCM 解码能力。
- **重采样**：源采样率与输出设备不一致时使用 `rubato` 重采样；声道数不一致时进行声道映射。
- **输出**：基于 `cpal` 输出到默认音频设备，使用 `ringbuf` 维护约 200 ms 的环形缓冲，支持暂停、跳转、切歌与结束事件。
- **播放策略**：优先选择用户偏好的音质，若该档位不可用则回退到可用档位；支持无版权替换曲目查找；连续最多自动跳过 5 首不可播放曲目。
- **音量与静音**：维护非零音量记忆 `last_unmuted_volume`，静音后再次取消静音或再次拖动音量可恢复此前的实际音量；音量、静音状态与播放模式跨重启持久化。

### 缓存与存储

| 层级 | 实现 | 说明 |
| --- | --- | --- |
| 接口响应缓存 | `moka` 同步缓存 + `TtlCache` | 按端点新鲜度设置 TTL：目录 600 秒、发现流 300 秒、歌单 30 秒、播放地址 60 秒；有副作用的接口绕过缓存。相同请求通过 single-flight 合并。 |
| 音频磁盘缓存 | `BlobCache` | 分片/整文件落盘，支持并发读取同一文件；按最近使用时间从旧到新淘汰，淘汰时保护正在下载的文件并清理遗留 `.part` 文件；默认上限 2 GiB，可在设置中调整。 |
| 本地元数据 | `redb`（`lyra.redb`） | 保存设备指纹、账户元信息、设置与播放模式，带 `schema_version` 校验与迁移入口。 |
| 凭据 | Windows 凭据管理器（`keyring` 的 `windows-native` 后端） | 服务名 `lyra.kugou`；`token` 与 `vip_token` 不以明文写入 `lyra.redb`。 |

### 安全与协议

- 整个工作区的 8 个 crate 均在顶层启用 `#![forbid(unsafe_code)]`。
- 请求签名、AES/RSA 加密、MD5/SHA-256、Base64、KRC 歌词解密与设备指纹模拟集中在 `lyra-proto`，并有固定测试向量。
- TLS 仅使用 `rustls`（`rustls-tls-native-roots`），禁止 `native-tls`、`openssl` 与 `openssl-sys`。
- CLI 与日志输出对令牌进行掩码处理（如 `abc…456`），长手机号掩码由 `mask_mobile` 负责。

## 架构

```mermaid
flowchart TD
    Desktop["lyra（crates/desktop）<br/>二进制入口：无参数启动 GUI，有参数进入 CLI"]
    UI["lyra-ui<br/>GPUI 视图、主题、动效、桥接"]
    App["lyra-app<br/>Kugou 用例门面、播放策略、CLI"]
    Proto["lyra-proto<br/>签名、密码学、设备指纹、KRC"]
    Api["lyra-api<br/>端点、编解码、缓存、Blob 下载、Transport"]
    Store["lyra-store<br/>redb 存储、凭据接口"]
    Audio["lyra-audio<br/>流式抓取、解码、重采样、输出"]
    Xtask["xtask<br/>依赖审计与发布打包"]

    Desktop --> UI
    Desktop --> App
    UI --> App
    UI --> Api
    UI --> Audio
    App --> Proto
    App --> Api
    App --> Store
    App --> Audio
    Api --> Proto
    Store --> Proto
    Audio -. Fetcher trait .-> App
```

### 工作区 Crate 清单

| Crate | 路径 | 职责 | 主要依赖 | 是否依赖 GPUI |
| --- | --- | --- | --- | :---: |
| `lyra-proto` | `crates/proto` | 请求签名、AES/RSA、KRC 解密、设备身份与行为指纹模拟 | `sha2`、`md-5`、`aes`、`cbc`、`rsa`、`flate2`、`zeroize` | 否 |
| `lyra-api` | `crates/api` | 端点请求与响应解码、`Transport` 抽象、TTL 缓存、single-flight、Blob 缓存 | `serde_json`、`moka`、`dashmap`、`reqwest`（可选 `http` feature）、`url` | 否 |
| `lyra-store` | `crates/store` | `redb` 元数据存储、设置与账户、凭据后端抽象 | `redb`、`keyring`、`serde` | 否 |
| `lyra-audio` | `crates/audio` | 解码、重采样、声道映射、环形缓冲输出、播放状态机 | `symphonia`、`cpal`、`rubato`、`ringbuf`、`crossbeam-channel` | 否 |
| `lyra-app` | `crates/app` | 业务用例门面 `Kugou`、音质回退与替换曲策略、CLI、Blob 抓取适配 | `tokio`、`lyra-api`（启用 `http`）、`lyra-store`、`lyra-audio` | 否 |
| `lyra-ui` | `crates/ui` | GPUI 界面与交互、主题调色板、封面取色、动效、后台消息桥接 | `gpui-kit`、`lyra-app`、`lyra-api`、`lyra-audio`、`image`、`reqwest` | 是 |
| `lyra` | `crates/desktop` | 可执行入口与 Windows 资源嵌入 | `lyra-app`、`lyra-ui`、`tokio` | 是 |
| `xtask` | `crates/xtask` | `audit` 依赖与 FFI 审计、`package` 发布打包 | `anyhow`、`sha2` | 否 |

> [!TIP]
> `lyra-api` 默认不启用 `http` feature，测试通过 `MockTransport` 注入响应；`lyra-app` 与真实运行路径才启用 `reqwest` 传输。

### 已接入的上游能力

| 分类 | 端点模块 | 能力 |
| --- | --- | --- |
| 会话 | `endpoint/session.rs` | 发送短信验证码、手机号登录、用户资料、设备注册 |
| 搜索 | `endpoint/search.rs` | 单曲 / 专辑 / 歌手 / 歌单搜索，专辑与歌手曲目列表 |
| 音乐库 | `endpoint/library.rs`、`endpoint/playlist.rs` | 用户歌单、歌单曲目分页、收藏、添加/移除歌单曲目 |
| 内容流 | `endpoint/flow.rs` | 每日推荐、个人 FM、首页发现 |
| 电台 | `endpoint/catalog.rs` | 电台分类、推荐电台、频道歌曲 |
| 播放 | `endpoint/audio.rs`、`endpoint/privilege.rs` | 音质权益矩阵、播放地址解析、VIP 状态与每日畅听领取 |
| 歌词 | `endpoint/lyrics.rs` | 歌词搜索、KRC/LRC 下载与解析（支持 `[mm:ss.xx]` 与 KRC 时间戳） |

## 快速开始

### 环境要求

- **操作系统**：Windows 10 / 11（x86_64）
- **Rust 工具链**：Rust 1.99+，Edition 2024（见 `Cargo.toml` 与 `rust-toolchain.toml`）
- **C/C++ 构建工具**：Visual Studio MSVC 构建工具（`cpal`、`ring` 等需要）
- **打包工具（可选）**：[Inno Setup 6](https://jrsoftware.org/isdl.php)，可通过 `winget install JRSoftware.InnoSetup` 安装
- `.cargo/config.toml` 已为 `x86_64-pc-windows-msvc` 开启 `+crt-static` 静态 CRT 链接

### 构建与运行

```powershell
# 调试运行图形客户端
cargo run -p lyra

# Release 配置运行（启用 LTO、单 codegen unit、panic=abort、strip 与 opt-level=3）
cargo run --release -p lyra

# 查看 CLI 帮助
cargo run -p lyra -- help
```

无参数启动时进入图形界面；携带任意参数时进入 CLI 模式。

### CLI 命令

| 命令 | 说明 |
| --- | --- |
| `code <手机号>` | 向手机号发送短信验证码 |
| `login <手机号> [验证码]` | 带验证码时执行登录并落盘；不带验证码时只触发下发验证码 |
| `whoami` | 查看登录状态、userid、设备标识与数据目录 |
| `playlists` | 列出全部歌单及 `global_collection_id` |
| `tracks <global_id> [页号]` | 列出歌单曲目，默认第 1 页 |
| `rights <hash> [专辑id]` | 打印指定曲目的音质权益矩阵 |
| `url <hash> [专辑id] [音质]` | 解析播放地址与音质、体积、备用节点 |
| `download <hash> [专辑id] <输出文件>` | 下载音频并校验文件头魔数（`fLaC` / `OggS` 等） |
| `daily` | 每日推荐歌曲 |
| `fm` | 个人电台一页 |
| `stations` | 推荐电台频道 |
| `classes` | 电台分类 |
| `station <fmid> [offset]` | 指定频道的歌曲 |
| `vip` | 查看 VIP 状态与到期时间 |
| `claim` | 领取每日畅听 VIP（重复领取按幂等处理） |
| `help` | 显示帮助 |

> [!WARNING]
> `hash` 之后的参数按位置依次解析，不需要专辑 ID 时必须传入空字符串占位：
>
> ```powershell
> cargo run -p lyra -- url <hash> "" 320
> cargo run -p lyra -- download <hash> "" out.flac
> ```
>
> 若在专辑 ID 位置直接写 `320` 等音质标记，CLI 会明确报错提示补上空占位符。

### 数据目录

数据目录按以下优先级确定：

1. 环境变量 `LYRA_DATA_DIR`
2. `%LOCALAPPDATA%\lyra`
3. 当前目录下的 `.lyra-data`

目录内主要文件：

| 文件 / 目录 | 说明 |
| --- | --- |
| `lyra.redb` | 设备标识、账户元数据、设置与播放模式 |
| `blobs/` | 默认音频缓存目录（可在设置中改为自定义路径） |

### 默认设置

| 设置项 | 默认值 | 可选值 / 范围 |
| --- | --- | --- |
| 音量 | `0.8` | `0.0` – `1.0`，持久化并支持静音状态记忆 |
| 音质偏好 | `flac` | `128` / `320` / `flac` / `high` |
| 缓存目录 | 数据目录下的 `blobs` | 设置页可留空恢复默认或填写自定义路径 |
| 缓存容量上限 | 2 GiB | 512 MiB / 1 GiB / 2 GiB / 4 GiB |
| 播放模式 | 列表循环 | 列表循环 / 单曲循环 / 随机播放 |
| 静音 | `false` | 与音量一同持久化 |
| 主题 | 浅色 | 浅色 / 深色 / 跟随系统 |

## 测试与质量保障

### 本地命令

```powershell
# 代码格式检查
cargo fmt --all --check

# 全工作区严格 Clippy（工作区已将 unsafe_code 设为 forbid）
cargo clippy --workspace --all-targets --locked -- -D warnings

# 全工作区离线测试
cargo test --workspace --locked

# Release 配置编译检查
cargo build --release --locked -p lyra

# 依赖与 FFI 供应链审计
cargo run -p xtask --locked -- audit

# 许可证与安全公告检查（需预先安装 cargo-deny）
cargo deny check
```

仓库还提供简写别名：

```powershell
cargo xtask audit
cargo xtask package
cargo lint
```

### 测试覆盖

- 工作区包含 **300 余个**自动化测试，默认测试全部离线，依赖 `MockTransport`、临时目录与合成音频样本，不需要真实账号。
- `lyra-proto` 使用固定黄金向量校验签名、AES、RSA、KRC、设备 mid 与指纹事件。
- `lyra-api` 覆盖缓存 TTL、single-flight、分页解析、Blob 并发下载与配额淘汰。
- `lyra-app` 的端到端测试覆盖登录、搜索、歌单、播放地址回退、无版权替换、VIP/权益与持久化。
- `lyra-audio` 覆盖重采样、解码、seek、播放结束事件与输出设备可用性；没有音频输出设备的环境会跳过依赖真实设备的用例。
- 真实 Windows 凭据管理器测试默认忽略，可按需显式执行：

```powershell
cargo test -p lyra-store -- --ignored
```

### 持续集成

[`.github/workflows/ci.yml`](.github/workflows/ci.yml) 在推送到 `main`、创建 `v*` 标签以及 Pull Request 时运行，流程依次为：

- [ ] 格式检查：`cargo fmt --all --check`
- [ ] Clippy：`RUSTFLAGS=-D warnings` + `cargo clippy --workspace --all-targets --locked -- -D warnings`
- [ ] 测试：`cargo test --workspace --locked`
- [ ] Release 配置编译：`cargo build --release --locked -p lyra`
- [ ] 依赖审计：`cargo run -p xtask --locked -- audit`
- [ ] 许可证与安全公告：`cargo deny check`

### 依赖策略

- `deny.toml` 将依赖图目标固定为 `x86_64-pc-windows-msvc`，拒绝 `native-tls`、`openssl`、`openssl-sys`、未知 registry 与未知 git 源。
- `xtask audit` 扫描 `cargo tree --workspace`：除明确允许的 Windows FFI crate 与作为 TLS 密码学实现的 `ring` 外，发现未登记的 `-sys` / `-ffi` crate 会失败；并校验 `schannel` 仅经 `rustls-native-certs` 引入、`keyring` 启用 `windows-native` 后端。
- 工作区 Clippy 启用 `pedantic` 与 `unwrap_used`、`expect_used`（警告），`todo`、`dbg_macro` 与 `unsafe_code` 为拒绝级别；测试模块通过局部 `allow` 放宽。

## 发布与打包

执行 `cargo xtask package` 或推送 `v*` 标签会触发发布流程：

```powershell
cargo xtask package
```

脚本会先执行 `cargo build --release --locked -p lyra`，随后在 `target/dist/` 生成：

| 产物 | 文件名格式 | 说明 |
| --- | --- | --- |
| 安装程序 | `Lyra-v<version>-windows-x64-setup.exe` | 由 Inno Setup（`installer/lyra.iss`）构建；支持自定义目录、开始菜单与可选桌面快捷方式、标准卸载项；默认按最低权限安装并允许提权。本地产包时若未找到 `ISCC.exe` 会跳过并给出提示，CI 中会自动安装 Inno Setup。 |
| 便携包 | `Lyra-v<version>-windows-x64-portable.zip` | 仅压缩 `lyra.exe`，解压即用。 |
| 校验清单 | `checksums.sha256` | 对 `target/dist/` 下全部 `.exe` 与 `.zip` 生成 SHA-256 校验值。 |

发布工作流 [`.github/workflows/release.yml`](.github/workflows/release.yml) 在推送 `v*` 标签时：

1. 校验标签版本与 `Cargo.toml` 中的版本一致，否则失败；
2. 使用 `stable` 工具链编译 Release 二进制；
3. 执行 `cargo run -p xtask --locked -- package`；
4. 上传构建产物并创建 GitHub Release，附带安装包、便携包与校验清单。

当前版本：**v0.4.0**（历史标签：`v0.1.0`、`v0.2.0`、`v0.3.0`、`v0.4.0`）。

## 目录结构

```text
.
├── .cargo/config.toml          # xtask / lint 别名与静态 CRT 配置
├── .github/workflows/          # CI 与 Release 工作流
├── assets/logo.svg             # 项目标志
├── crates/
│   ├── proto/                  # 协议原语、签名、加密、设备身份与指纹
│   ├── api/                    # 端点编解码、缓存、Blob 缓存与传输抽象
│   ├── store/                  # redb 本地存储与 Windows 凭据管理
│   ├── audio/                  # 解码、重采样、环形缓冲与播放引擎
│   ├── app/                    # 服务门面、播放策略、CLI 与端到端测试
│   ├── ui/                     # GPUI 视图、主题、动效与桥接
│   ├── desktop/                # lyra 可执行入口与 Windows 资源
│   └── xtask/                  # 审计与打包任务
├── installer/lyra.iss          # Inno Setup 安装脚本与图标
├── Cargo.toml                  # 工作区清单、统一 lint 与 Release 配置
├── deny.toml                   # cargo-deny 策略
├── rust-toolchain.toml         # 工具链组件声明
├── rustfmt.toml                # 格式化配置（行宽 120、Unix 换行）
└── clippy.toml                 # Clippy 最低支持 Rust 版本（1.99）
```

## 已知限制

- 仅支持 Windows x64；其他平台无法使用内置安装包与 Windows 凭据管理器后端。
- 客户端依赖第三方上游服务，接口可用性、音质权益与 VIP 规则由上游决定；无版权、仅试听或需要会员的曲目可能无法完整播放或仅返回试听片段。
- 图形界面的歌词匹配、封面与头像加载依赖网络；离线状态下仅能播放已缓存内容。
- 设置页的「清除网络缓存」仅清理接口响应缓存，不删除磁盘音频缓存文件。

## 贡献与许可

- 提交前请至少运行 `cargo fmt --all --check`、`cargo clippy --workspace --all-targets --locked -- -D warnings` 与 `cargo test --workspace --locked`。
- 项目使用 MIT 许可证开源。
